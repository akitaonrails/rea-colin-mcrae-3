#pragma once
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
struct StageRules {
  const char *section = nullptr;
  char file[8]{};
  float brake = 14.f;
  bool loop = false;
};
inline StageRules stageRules(const char *id) {
  struct Site {
    const char *tag, *name;
    float grip;
  };
  const Site sites[] = {{"AUS", "Australia", .78f}, {"FIN", "Finland", .79f},
                        {"GRE", "Greece", .73f},    {"JAP", "Japan", .81f},
                        {"SPA", "Spain", 1.f},      {"SWE", "Sweden", .59f},
                        {"UK", "UK", .75f},         {"USA", "USA", .8f}};
  for (auto site : sites) {
    int n = int(strlen(site.tag));
    if (strncmp(id, site.tag, n))
      continue;
    const char *tail = id + n;
    if (*tail >= '1' && *tail <= '3' && !strcmp(tail + 1, "SSS"))
      ++tail;
    bool loop = !strcmp(tail, "SSS");
    if (!loop && strcmp(tail, "SHK") &&
        !(strlen(tail) == 2 && tail[0] >= '1' && tail[0] <= '3' &&
          tail[1] >= '1' && tail[1] <= '6'))
      break;
    StageRules a;
    a.section = site.name;
    a.loop = loop;
    a.brake = 14.f * site.grip;
    snprintf(a.file, sizeof a.file, "%s%s", site.tag, tail);
    return a;
  }
  return {};
}
template <class P>
int matchPoint(const P *line, int n, P car, bool loop, int previous) {
  float best = 625.f;
  int found = -1;
  auto test = [&](int i, bool local) {
    const auto &p = line[i];
    float x = car.x - p.x, y = car.y - p.y - .68f, z = car.z - p.z;
    float d = x * x + z * z + 3 * y * y;
    if (local && d >= 49)
      return;
    if (d < best) {
      best = d;
      found = i;
    }
  };
  if (previous >= 0) {
    for (int j = previous - 15; j <= previous + 24; j++) {
      int i = loop ? (j + n) % n : j;
      if (i >= 0 && i < n)
        test(i, true);
    }
    if (found >= 0)
      return found;
  }
  for (int i = 0; i < n; i++)
    test(i, false);
  return found;
}
