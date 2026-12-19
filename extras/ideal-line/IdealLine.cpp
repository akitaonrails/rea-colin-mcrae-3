// Colin McRae Rally 3, retail 1.1 B. Optional Direct3D9 add-on, all rallies.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include "ColorControl.h"
#include "Chevron.h"
#include "PlanCue.h"
#include "StageRules.h"
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <d3d9.h>
#include <wincrypt.h>
#include <windows.h>
#include <xinput.h>
static StageRules rules;
static const char *section() { return rules.section; }
static int actual;
struct Bank {
  float left, right;
};
static Bank bank[16000];
using Dev = IDirect3DDevice9;
static IDirect3DTexture9 *label;
static Dev *labelDev;
using End = HRESULT(WINAPI *)(Dev *);
static End finish;
static wchar_t root[MAX_PATH];
static char stage[9];
static bool enabled = true, held = false;
static LineMotion motion;
static ArrowColor arrows[guide::slots];
static unsigned int frame = 1;
struct Point {
  float x, y, z, limit;
};
static Point line[16000];
static int count, nearby;
static float speed;
// Save a single bit per country in the opt-in overlay folder. Replace
// a complete file so an existing hard link is never written through.
static void preferencePath(wchar_t *dst) {
  swprintf(dst, MAX_PATH, L"%lsLines\\%hs.enabled", root, section());
}
static bool preference() {
  wchar_t path[MAX_PATH];
  preferencePath(path);
  auto f = _wfopen(path, L"rb");
  if (!f)
    return true;
  int c = fgetc(f);
  fclose(f);
  return c != '0';
}
static void savePreference() {
  wchar_t dir[MAX_PATH], path[MAX_PATH], tmp[MAX_PATH];
  swprintf(dir, MAX_PATH, L"%lsLines", root);
  preferencePath(path);
  if (!GetTempFileNameW(dir, L"idl", 0, tmp))
    return;
  auto f = _wfopen(tmp, L"wb");
  if (f) {
    bool ok = fputc(enabled ? '1' : '0', f) != EOF;
    if (fclose(f) == 0 && ok &&
        MoveFileExW(tmp, path, MOVEFILE_REPLACE_EXISTING))
      return;
  }
  DeleteFileW(tmp);
}
static void releaseLabel() {
  if (label) {
    label->Release();
    label = nullptr;
  }
  labelDev = nullptr;
}
static void track() {
  char id[9]{};
  const char *source = (const char *)0x6fa358;
  for (int i = 0; i < 8 && source[i]; i++) {
    char c = source[i];
    id[i] = (c >= 'a' && c <= 'z') ? c - 'a' + 'A' : c;
  }
  if (!strcmp(stage, id))
    return;
  strcpy(stage, id);
  actual = count = 0;
  nearby = -1;
  motion = {};
  frame += 2;
  speed = 0;
  rules = stageRules(stage);
  if (!rules.section)
    return;
  enabled = preference();
  releaseLabel();
  wchar_t path[MAX_PATH];
  swprintf(path, MAX_PATH, L"%lsLines\\%hs.bin", root, rules.file);
  FILE *f = _wfopen(path, L"rb");
  if (!f)
    return;
  actual = fread(line, sizeof(Point), 16000, f);
  fclose(f);
  if (actual < 200 || actual > 15800) {
    actual = 0;
    return;
  }
  for (int i = 0; i < actual; i++) {
    auto p = line[i];
    if (!std::isfinite(p.x) || !std::isfinite(p.y) || !std::isfinite(p.z) ||
        !(p.limit > 0 && p.limit < 90)) {
      actual = 0;
      return;
    }
  }
  count = actual;
  swprintf(path, MAX_PATH, L"%lsLines\\%hs.bank", root, rules.file);
  f = _wfopen(path, L"rb");
  if (!f || fread(bank, sizeof(Bank), count, f) != size_t(count))
    memset(bank, 0, sizeof bank);
  if (f)
    fclose(f);
  for (int i = 0; i < count; i++)
    if (!(fabsf(bank[i].left) < 1 && fabsf(bank[i].right) < 1))
      bank[i] = {};
  if (rules.loop) {
    std::copy_n(line, 160, line + actual);
    std::copy_n(bank, 160, bank + actual);
    count += 160;
  }
}
struct V {
  float x, y, z, rhw;
  DWORD color;
};
static V vertices[6000];
static int used;
static void tri(V a, V b, V c) {
  if (used + 3 > 6000 || a.rhw <= 0 || b.rhw <= 0 || c.rhw <= 0)
    return;
  vertices[used++] = a;
  vertices[used++] = b;
  vertices[used++] = c;
}
static V project(const Point &p, const D3DVIEWPORT9 &vp, DWORD color) {
  const float *m = (float *)0x986760;
  const float *proj = (float *)0x9867d0;
  auto view = [&](int i) {
    return p.x * m[i] + (p.y + .072f) * m[i + 4] + p.z * m[i + 8] + m[i + 12];
  };
  float w = view(2);
  if (!(w > 1.5f && w < 135))
    return {};
  float r = 1 / w;
  return {vp.X + .5f * vp.Width * (1.f + view(0) * proj[0] * r + proj[8]),
          vp.Y + .5f * vp.Height * (1.f - view(1) * proj[5] * r - proj[9]),
          proj[10] + proj[14] * r - .000025f, r, color};
}

static void build(const D3DVIEWPORT9 &vp, bool paused) {
  used = 0;
  if (count < 20 || fabsf(*(float *)0x9867fc - 1.f) > .001f)
    return;
  Point car{};
  memcpy(&car, (void *)0x5c41d0, 3 * sizeof(float));
  LARGE_INTEGER t, f;
  QueryPerformanceCounter(&t);
  QueryPerformanceFrequency(&f);
  double now = (double)t.QuadPart / f.QuadPart;
  motion.sample(now, car.x, car.z, paused);
  speed = motion.speed;
  frame += motion.reset ? 2 : 1;
  int closest =
      matchPoint(line, actual, car, rules.loop, motion.reset ? -1 : nearby);
  if (closest < 0)
    return;
  nearby = closest;
  if (!enabled)
    return;
  // Give each marker one colour and one history, including over the lap seam.
  const int total = guide::markers(actual);
  const int first = closest * total / actual;
  for (int k = first; k <= first + 30; k++) {
    if (!rules.loop && k >= total)
      break;
    const int head = guide::station(k, actual, total);
    const float ahead = .75f * (head - closest);
    if (ahead <= 3.f || ahead >= 103.f || head + 3 >= count)
      continue;
    Point road[3][5]{};
    if (!guide::geometry(line, bank, count, head, road))
      continue;
    const float delta =
        plannedCue(line, count, closest, head, speed, rules.brake);
    const DWORD rgb = arrows[k % total].update(delta, motion.dt, frame);
    const float fade = std::clamp((103.f - ahead) / 34.f, 0.f, 1.f) *
                       std::clamp((ahead - 3.f) / 3.f, 0.f, 1.f);
    const DWORD color = rgb | (DWORD(218 * fade) << 24);
    V grid[3][5];
    for (int row = 0; row < 3; row++)
      for (int col = 0; col < 5; col++)
        grid[row][col] = project(road[row][col], vp, color);
    for (int row = 0; row < 2; row++)
      for (int col = 0; col < 4; col++) {
        const auto *a = grid[row] + col, *b = grid[row + 1] + col;
        tri(a[0], a[1], b[0]);
        tri(b[0], a[1], b[1]);
      }
  }
}
static void drawMenu(Dev *d, D3DVIEWPORT9 vp) {
  constexpr int W = 440, H = 64;
  if (label && labelDev != d)
    releaseLabel();
  if (!label) {
    if (FAILED(d->CreateTexture(W, H, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED,
                                &label, nullptr)))
      return;
    labelDev = d;
    BITMAPINFO info = {};
    info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    info.bmiHeader.biWidth = W;
    info.bmiHeader.biHeight = -H;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    HDC dc = CreateCompatibleDC(nullptr);
    DWORD *bits = nullptr;
    auto bmp =
        CreateDIBSection(dc, &info, DIB_RGB_COLORS, (void **)&bits, nullptr, 0);
    if (!bmp || !bits) {
      DeleteDC(dc);
      if (bmp)
        DeleteObject(bmp);
      releaseLabel();
      return;
    }
    auto ob = SelectObject(dc, bmp);
    auto font = CreateFontA(-28, 0, 0, 0, 800, 0, 0, 0, DEFAULT_CHARSET, 0, 0,
                            ANTIALIASED_QUALITY, 0, "Arial");
    auto old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, RGB(255, 255, 255));
    TextOutA(dc, 84, 16, "IDEAL LINE", 10);
    SetTextColor(dc, enabled ? RGB(56, 245, 128) : RGB(255, 206, 48));
    TextOutA(dc, 344, 16, enabled ? "ON" : "OFF", enabled ? 2 : 3);
    auto pen = CreatePen(PS_SOLID, 1, RGB(255, 207, 38));
    auto op = SelectObject(dc, pen);
    auto brush = CreateSolidBrush(RGB(255, 207, 38));
    auto obr = SelectObject(dc, brush);
    Ellipse(dc, 19, 11, 61, 53);
    SetTextColor(dc, RGB(12, 15, 20));
    TextOutA(dc, 31, 16, "Y", 1);
    GdiFlush();
    D3DLOCKED_RECT r;
    const bool locked = SUCCEEDED(label->LockRect(0, &r, nullptr, 0));
    if (locked) {
      for (int y = 0; y < H; y++)
        for (int x = 0; x < W; x++) {
          DWORD c = bits[y * W + x] & 0xffffff;
          ((DWORD *)((BYTE *)r.pBits + y * r.Pitch))[x] = x < 5 ? 0xffffcf26
                                                          : c   ? 0xff000000 | c
                                                                : 0xdf0a0d10;
        }
      label->UnlockRect(0);
    }
    SelectObject(dc, old);
    SelectObject(dc, ob);
    SelectObject(dc, op);
    SelectObject(dc, obr);
    DeleteObject(brush);
    DeleteObject(pen);
    DeleteObject(bmp);
    DeleteObject(font);
    DeleteDC(dc);
    if (!locked) {
      releaseLabel();
      return;
    }
  }
  struct T {
    float x, y, z, rhw, u, v;
  };
  float l = vp.X + vp.Width * .064f - .5f, top = vp.Y + .721f * vp.Height - .5f,
        b = top + vp.Height * H / 1080.f, r = l + vp.Height * W / 1080.f;
  T box[] = {{l, top, 0, 1, 0, 0},
             {r, top, 0, 1, 1, 0},
             {l, b, 0, 1, 0, 1},
             {r, b, 0, 1, 1, 1}};
  d->SetRenderState(D3DRS_ZENABLE, FALSE);
  d->SetTexture(0, label);
  d->SetTextureStageState(0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
  d->SetTextureStageState(0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
  d->SetTextureStageState(0, D3DTSS_TEXCOORDINDEX, 0);
  d->SetTextureStageState(0, D3DTSS_TEXTURETRANSFORMFLAGS, D3DTTFF_DISABLE);
  d->SetSamplerState(0, D3DSAMP_MINFILTER, D3DTEXF_LINEAR);
  d->SetSamplerState(0, D3DSAMP_MAGFILTER, D3DTEXF_LINEAR);
  d->SetFVF(D3DFVF_XYZRHW | D3DFVF_TEX1);
  d->DrawPrimitiveUP(D3DPT_TRIANGLESTRIP, 2, box, sizeof(T));
}

static bool focused() {
  HWND fg = GetForegroundWindow();
  DWORD pid = 0;
  return fg && GetWindowThreadProcessId(fg, &pid) &&
         pid == GetCurrentProcessId();
}
static void render(Dev *d) {
  track();
  if (!count)
    return;
  bool paused = *(int *)0x6a1cc0 == 1;
  XINPUT_STATE state = {};
  bool pressed =
      paused && focused() &&
      ((GetAsyncKeyState(VK_F6) & 0x8000) ||
       (XInputGetState(0, &state) == ERROR_SUCCESS &&
        (state.Gamepad.wButtons & XINPUT_GAMEPAD_Y)));
  if (pressed && !held) {
    enabled = !enabled;
    savePreference();
    releaseLabel();
  }
  held = pressed;
  D3DVIEWPORT9 vp;
  if (FAILED(d->GetViewport(&vp)))
    return;
  build(vp, paused);
  if (!used && !paused)
    return;
  IDirect3DStateBlock9 *block = nullptr;
  if (FAILED(d->CreateStateBlock(D3DSBT_ALL, &block)))
    return;
  d->SetPixelShader(nullptr);
  d->SetVertexShader(nullptr);
  auto rs = [&](D3DRENDERSTATETYPE s, DWORD v) { d->SetRenderState(s, v); };
  rs(D3DRS_ZENABLE, D3DZB_TRUE);
  rs(D3DRS_ZWRITEENABLE, 0);
  rs(D3DRS_ZFUNC, D3DCMP_LESSEQUAL);
  rs(D3DRS_CULLMODE, D3DCULL_NONE);
  rs(D3DRS_ALPHATESTENABLE, 0);
  rs(D3DRS_FOGENABLE, 0);
  rs(D3DRS_LIGHTING, 0);
  rs(D3DRS_STENCILENABLE, 0);
  rs(D3DRS_ALPHABLENDENABLE, 1);
  rs(D3DRS_SCISSORTESTENABLE, 0);
  rs(D3DRS_CLIPPLANEENABLE, 0);
  rs(D3DRS_COLORWRITEENABLE, 15);
  rs(D3DRS_BLENDOP, D3DBLENDOP_ADD);
  rs(D3DRS_SRCBLEND, D3DBLEND_SRCALPHA);
  rs(D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
  rs(D3DRS_SEPARATEALPHABLENDENABLE, FALSE);
  d->SetTexture(0, nullptr);
  d->SetTextureStageState(0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
  d->SetTextureStageState(0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG1);
  d->SetTextureStageState(0, D3DTSS_COLORARG1, D3DTA_DIFFUSE);
  d->SetTextureStageState(0, D3DTSS_ALPHAARG1, D3DTA_DIFFUSE);
  d->SetTextureStageState(1, D3DTSS_COLOROP, D3DTOP_DISABLE);
  d->SetTextureStageState(1, D3DTSS_ALPHAOP, D3DTOP_DISABLE);
  if (used) {
    d->SetFVF(D3DFVF_XYZRHW | D3DFVF_DIFFUSE);
    d->DrawPrimitiveUP(D3DPT_TRIANGLELIST, used / 3, vertices, sizeof(V));
  }
  if (paused)
    drawMenu(d, vp);
  block->Apply();
  block->Release();
}
static HRESULT WINAPI present(Dev *d) {
  if (d == *(Dev **)0x983120)
    render(d);
  return finish(d);
}
// The absolute addresses below apply only to edition.rs variant B.
// Read the executable before accessing even one game address.
static bool supported() {
  const DWORD len = GetModuleFileNameW(nullptr, root, MAX_PATH);
  if (!len || len > MAX_PATH - 48 || !wcsrchr(root, L'\\'))
    return false;
  auto f = _wfopen(root, L"rb");
  if (!f)
    return false;
  HCRYPTPROV provider = 0;
  HCRYPTHASH hash = 0;
  bool ok = CryptAcquireContextW(&provider, nullptr, nullptr, PROV_RSA_AES,
                                 CRYPT_VERIFYCONTEXT) &&
            CryptCreateHash(provider, CALG_SHA_256, 0, 0, &hash);
  BYTE buf[8192];
  while (ok) {
    auto n = fread(buf, 1, sizeof buf, f);
    if (!n) {
      ok = !ferror(f);
      break;
    }
    ok = CryptHashData(hash, buf, DWORD(n), 0);
  }
  fclose(f);
  BYTE digest[32];
  DWORD n = sizeof digest;
  ok = ok && CryptGetHashParam(hash, HP_HASHVAL, digest, &n, 0) &&
       n == sizeof digest;
  if (hash)
    CryptDestroyHash(hash);
  if (provider)
    CryptReleaseContext(provider, 0);
  if (!ok)
    return false;
  char hex[65];
  for (int i = 0; i < 32; i++)
    snprintf(hex + 2 * i, 3, "%02x", unsigned(digest[i]));
  if (strcmp(
          hex,
          "c56344b4c2a08844cbe8d80cdbcc7f3c22ad1f5eb515474dba7845268812811c"))
    return false;
  wcsrchr(root, L'\\')[1] = 0;
  // The launcher writes its manifest only in the private runtime.
  wchar_t marker[MAX_PATH];
  swprintf(marker, MAX_PATH, L"%ls.cmr3-manifest", root);
  return GetFileAttributesW(marker) != INVALID_FILE_ATTRIBUTES;
}
static DWORD WINAPI setup(void *) {
  if ((uintptr_t)GetModuleHandleW(nullptr) != 0x400000 || !supported())
    return 0;
  for (int j = 0; j < 2400; j++) {
    Sleep(50);
    Dev *d = *(Dev *volatile *)0x983120;
    if (!d)
      continue;
    void **entry = *(void ***)d + 42;
    DWORD prot;
    if (!VirtualProtect(entry, sizeof(void *), PAGE_READWRITE, &prot))
      return 0;
    finish = (End)*entry;
    InterlockedCompareExchangePointer(entry, (void *)present, (void *)finish);
    VirtualProtect(entry, sizeof(void *), prot, &prot);
    break;
  }
  return 0;
}
BOOL WINAPI DllMain(HINSTANCE h, DWORD reason, LPVOID) {
  if (reason == DLL_PROCESS_ATTACH) {
    DisableThreadLibraryCalls(h);
    HANDLE worker = CreateThread(nullptr, 0, setup, nullptr, 0, nullptr);
    if (worker)
      CloseHandle(worker);
  }
  return TRUE;
}
