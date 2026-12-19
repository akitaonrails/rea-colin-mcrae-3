#include "Chevron.h"
#include "ColorControl.h"
#include "PlanCue.h"
#include "StageRules.h"
#include <cassert>
struct Point {
  float x, y, z, limit;
};
Point p[16000];
int main(int argc, char **argv) {
  assert(!stageRules("SPAINT").section && !stageRules("../").section);
  assert(!strcmp(stageRules("UK21").file, "UK21"));
  assert(!strcmp(stageRules("JAP1SSS").file, "JAPSSS"));
  assert(stageRules("FINSHK").section);
  assert(ArrowColor::band(0) == 2);
  assert(ArrowColor::palette(0) == 0x00b7ff &&
         ArrowColor::palette(3) == 0xff220c);
  struct Slope {
    float left, right;
  };
  Point flat[12]{}, mark[3][5]{};
  Slope bank[12]{};
  for (int i = 0; i < 12; i++) {
    flat[i].x = i * .75f;
    bank[i] = {-.05f, .05f};
  }
  assert(guide::geometry(flat, bank, 12, 5, mark));
  assert(mark[1][0].y < 0 && mark[1][4].y > 0);
  assert(mark[0][2].x > mark[0][0].x && mark[0][2].x > mark[0][4].x);
  assert(!guide::geometry(flat, bank, 12, 9, mark));
  ArrowColor c;
  c.update(-6, 0, 1);
  c.update(2, 0.016f, 2);
  assert(c.state == 0);
  for (unsigned int i = 3; i < 20; i++)
    c.update(2, 0.016f, i);
  assert(c.state == 3);
  for (int a = 1; a < argc; a++) {
    auto opt = stageRules(argv[a]);
    assert(opt.section && !strcmp(opt.file, argv[a]));
    char file[100];
    snprintf(file, 100, "Lines/%s.bin", opt.file);
    auto f = fopen(file, "rb");
    assert(f);
    int n = fread(p, sizeof(Point), 16000, f);
    fclose(f);
    assert(n > 200 && n < 15800);
    if (opt.loop)
      std::copy_n(p, 160, p + n);
    int total = guide::markers(n);
    assert(total <= guide::slots);
    int end = opt.loop ? n + 160 : n;
    static Slope slopes[16000]{};
    snprintf(file, sizeof(file), "Lines/%s.bank", opt.file);
    f = fopen(file, "rb");
    assert(f);
    assert(fread(slopes, sizeof(Slope), n, f) == size_t(n));
    fclose(f);
    if (opt.loop)
      std::copy_n(slopes, 160, slopes + n);
    for (int k = 1; k < total + (opt.loop ? 26 : 0); ++k) {
      int j = guide::station(k, n, total),
          last = guide::station(k - 1, n, total);
      assert(j - last >= 4 && j - last <= 6);
      if (j + 4 >= end)
        continue;
      assert(guide::geometry(p, slopes, end, j, mark));
      for (const auto &row : mark)
        for (auto &v : row)
          assert(std::isfinite(v.x) && std::isfinite(v.y) &&
                 std::isfinite(v.z));
    }
    int prev = -1, stats[4] = {}, lost = 0;
    for (int i = 0; i < n + (opt.loop ? 128 : 0); i++) {
      int j = i % n;
      auto car = p[j];
      car.y += .68f;
      prev = matchPoint(p, n, car, opt.loop, prev);
      if (prev != j)
        lost++;
      assert(std::isfinite(car.limit) && car.limit > 0 && car.limit < 70);
      if (j + 20 >= n && !opt.loop)
        continue;
      for (float ratio : {.7f, 1.f, 1.18f}) {
        float delta = plannedCue(p, n + (opt.loop ? 160 : 0), j, j + 12,
                                 ratio * car.limit, opt.brake);
        assert(std::isfinite(delta));
        ++stats[ArrowColor::band(delta)];
      }
    }
    printf("%s %d %d %d %d %d %d\n", argv[a], n, stats[0], stats[1], stats[2],
           stats[3], lost);
    assert(stats[0] && stats[1] && (stats[2] || stats[3]) && !lost);
  }
}
