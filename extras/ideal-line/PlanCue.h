#pragma once
#include <algorithm>
#include <cmath>
// Mechanical energy change per metre on the optimized line.
// Positive = drive, negative = decelerate. A short yellow lead prepares
// the driver without moving the planned braking zone earlier.
template <class P> static float cueDemand(const P *route, int n, int at) {
  int i = std::max(0, at - 5), j = std::min(n - 1, at + 6);
  auto energy = [](const P &p) {
    return .5f * p.limit * p.limit + 9.81f * p.y;
  };
  return (energy(route[j]) - energy(route[i])) / (.75f * (j - i));
}
template <class P>
static float plannedCue(const P *route, int n, int at, int head, float speed,
                        float braking = 14.f) {
  float force = cueDemand(route, n, head);
  float soon = cueDemand(route, n, std::min(n - 1, head + 12));
  float target = route[head].limit;
  float ahead = .75f * (head - at);
  // Live correction only within sight of the corner. A driver recovering
  // from a slow entry can accelerate until the braking envelope is reached.
  float attainable =
      speed * speed +
      2.f *
          std::max(1.35f, 8.6f - .157f * speed +
                              1.3f * std::clamp(12.f - speed, 0.f, 6.f)) *
          ahead -
      19.62f * (route[head].y - route[at].y);
  float margin = sqrtf(std::max(0.f, attainable)) - target;
  // At excessive entry speed, flag the extra braking distance for the
  // upcoming slowdown only. Exit arrows stay independent of this warning.
  if (ahead < 30.f && (soon < -2.f || force < .7f) &&
      speed * speed > target * target + 2.f * braking * ahead + 40.f)
    return 2.f;
  if (force < -2.f) {
    if (margin < -3.5f)
      return -6.f;
    if (margin < -1.f)
      return -2.f;
    // Moderate deceleration uses orange. Reserve red for harder braking
    // or entry above the braking envelope.
    return force < -.4f * braking || margin > 3.5f ? 2.f : 0.f;
  }
  if (soon < -2.f && margin >= -1.f)
    return -2.f;
  if (force < .7f && margin >= -1.f)
    return -2.f;
  return -6.f;
}
