#pragma once
#include <algorithm>
#include <cmath>

// Routes have one sample per 75 cm. Each arrow stays locked to a particular
// road station. Spread the remainder over a lap so the last gap also fits.
namespace guide {
constexpr int slots = 3200;
inline int markers(int n) { return (n + 2) / 5; }
inline int station(int i, int n, int total) {
  return (i * n + total / 2) / total;
}

// Three rows of five samples. Follow elevation and signed crossfall on each
// row instead of projecting a long strip from a single tangent plane.
template <class P, class B>
bool geometry(const P *path, const B *bank, int n, int at, P (&out)[3][5]) {
  if (at < 3 || at + 4 >= n)
    return false;
  for (int row = 0; row < 3; row++) {
    for (int col = 0; col < 5; col++) {
      const float lateral = (col - 2) * .317f;
      const float along = (row - 1) * .51f + .35f - 1.25f * std::abs(lateral);
      float t = along / .75f;
      int offset = int(std::floor(t)), j = at + offset;
      float frac = t - offset;
      auto mix = [&](float a, float b) { return a + frac * (b - a); };
      auto &p = out[row][col];
      const auto &a = path[j];
      const auto &b = path[j + 1];
      float dx = mix(b.x - path[j - 1].x, path[j + 2].x - a.x);
      float dz = mix(b.z - path[j - 1].z, path[j + 2].z - a.z);
      float len = std::hypot(dx, dz);
      if (!(len > .01f))
        return false;
      auto slope = [&](int k) {
        return lateral < 0 ? bank[k].left : bank[k].right;
      };
      p.x = mix(a.x, b.x) - dz * lateral / len;
      p.z = mix(a.z, b.z) + dx * lateral / len;
      p.y =
          mix(a.y, b.y) + mix(slope(j), slope(j + 1)) * std::abs(lateral) * 2.f;
    }
  }
  return true;
}
} // namespace guide
