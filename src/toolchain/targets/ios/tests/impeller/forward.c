#include "frame.h"
typedef int64_t (*sink)(double, double, double, double, int64_t);
static _Thread_local sink active;
int64_t impeller_test_rect(double x, double y, double w, double h,
                           int64_t color) {
  return active ? active(x, y, w, h, color) : -1;
}
int64_t osprey_draw(sink submit) {
  if (!submit || active || osprey_main() != 0)
    return -1;
  active = submit;
  int64_t count = osprey_frame_paint(32, 32);
  active = 0;
  return count;
}
