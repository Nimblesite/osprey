#include <stdio.h>
#include <stdint.h>
#include <math.h>
static double wave(int64_t i) { return (double)(((i * 37) & 255) - 128) * 0.0078125; }
int main(void) {
  static double line[24000];
  double block[160], sum = 0;
  int64_t head = 0;
  for (int64_t b = 0; b < 30000; b++) {
    for (int i = 0; i < 160; i++) block[i] = wave(b * 160 + i) + 0.5 * line[head + i];
    for (int i = 0; i < 160; i++) line[head + i] = block[i];
    head = (head + 160) % 24000;
    for (int i = 0; i < 160; i++) sum += block[i];
  }
  printf("%.1f\n", round(sum * 1000.0));
  return 0;
}
