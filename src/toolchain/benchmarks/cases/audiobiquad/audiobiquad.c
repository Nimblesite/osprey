#include <stdio.h>
#include <stdint.h>
#include <math.h>
static double sample(int64_t i) { return (double)(((i * 37) & 255) - 128) * 0.0078125; }
int main(void) {
  double x1 = 0, x2 = 0, y1 = 0, y2 = 0, sum = 0, block[160];
  for (int64_t b = 0; b < 30000; b++) {
    for (int i = 0; i < 160; i++) block[i] = sample(b * 160 + i);
    for (int i = 0; i < 160; i++) {
      double x = block[i];
      double y = 0.2 * x + 0.3 * x1 + 0.2 * x2 + 0.5 * y1 - 0.25 * y2;
      x2 = x1; x1 = x; y2 = y1; y1 = y; sum += y;
    }
  }
  printf("%.1f\n", round(sum * 1000.0));
  return 0;
}
