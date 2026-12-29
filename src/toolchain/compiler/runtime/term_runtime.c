// Terminal control runtime - raw mode, key reading, and ANSI helpers.
// Implements [BUILTIN-TERM].
//
// POSIX builds use termios + ioctl. The original terminal state is saved on the
// first raw-mode enable and an atexit handler restores cooked mode and shows the
// cursor so an uncaught exit never leaves the terminal wedged. Windows builds
// expose the same symbols, and each one fails with a reason.

#include "io_error.h"
#include "memory_refused.h"

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifndef _WIN32
#include <sys/ioctl.h>
#include <sys/select.h>
#include <termios.h>
#include <unistd.h>

static struct termios g_orig_termios;
static bool g_orig_saved = false;
static bool g_raw_active = false;

#define ANSI_SHOW_CURSOR "\x1b[?25h"
#define ANSI_HIDE_CURSOR "\x1b[?25l"
#define ANSI_CLEAR "\x1b[2J\x1b[H"
// Alternate screen buffer (what vim/htop/less use): a separate, no-scrollback
// surface. Entering it gives a clean canvas where clear+home redraws truly in
// place; leaving it restores the user's previous terminal contents verbatim.
#define ANSI_ALT_SCREEN_ON "\x1b[?1049h"
#define ANSI_ALT_SCREEN_OFF "\x1b[?1049l"

static bool g_alt_screen = false;

static void restore_terminal(void) {
  if (g_orig_saved && g_raw_active) {
    tcsetattr(STDIN_FILENO, TCSANOW, &g_orig_termios);
    g_raw_active = false;
  }
  fputs(ANSI_SHOW_CURSOR, stdout);
  if (g_alt_screen) {
    fputs(ANSI_ALT_SCREEN_OFF, stdout);
    g_alt_screen = false;
  }
  fflush(stdout);
}

// term_raw_mode(1) enables raw mode (no canonical line buffering, no echo) and
// switches to the alternate screen buffer so the TUI redraws in place without
// piling frames into scrollback; term_raw_mode(0) restores cooked mode and the
// original screen. ISIG stays enabled so Ctrl-C always terminates and the atexit
// handler can never leave the terminal stuck.
static int64_t enter_raw_mode(void) {
  if (!g_orig_saved) {
    if (tcgetattr(STDIN_FILENO, &g_orig_termios) != 0)
      return -1;
    g_orig_saved = true;
    atexit(restore_terminal);
  }
  struct termios raw = g_orig_termios;
  raw.c_lflag &= ~((tcflag_t)(ICANON | ECHO));
  raw.c_cc[VMIN] = 1;
  raw.c_cc[VTIME] = 0;
  if (tcsetattr(STDIN_FILENO, TCSANOW, &raw) != 0)
    return -2;
  g_raw_active = true;
  fputs(ANSI_ALT_SCREEN_ON ANSI_CLEAR, stdout);
  fflush(stdout);
  g_alt_screen = true;
  return 0;
}

static int64_t leave_raw_mode(void) {
  if (g_orig_saved && tcsetattr(STDIN_FILENO, TCSANOW, &g_orig_termios) != 0)
    return -2;
  g_raw_active = false;
  if (g_alt_screen) {
    fputs(ANSI_ALT_SCREEN_OFF, stdout);
    fflush(stdout);
    g_alt_screen = false;
  }
  return 0;
}

// Failure number N of termRawMode is RAW_MODE_REASONS[N - 1].
static const char *const RAW_MODE_REASONS[] = {"standard input is not a terminal",
                                               "the terminal refused the mode"};

int64_t term_raw_mode(int64_t on) {
  return OSP_IO_STATUS("termRawMode", "terminal", RAW_MODE_REASONS, on ? enter_raw_mode() : leave_raw_mode());
}

// One side of the window, or a failure of `op`. A side of 0 is one that the
// terminal doesn't know.
static int64_t term_side(const char *op, bool rows) {
  static const char *const REASONS[] = {"standard output is not a terminal that knows its size"};
  struct winsize ws;
  bool sized = ioctl(STDOUT_FILENO, TIOCGWINSZ, &ws) == 0 && ws.ws_col > 0;
  int64_t side = !sized ? 0 : rows ? ws.ws_row : ws.ws_col;
  return OSP_IO_STATUS(op, "terminal", REASONS, side > 0 ? side : -1);
}

int64_t term_cols(void) { return term_side("termCols", false); }
int64_t term_rows(void) { return term_side("termRows", true); }

// Reads a single byte; returns -1 on EOF/error.
static int read_one_byte(void) {
  unsigned char ch;
  ssize_t n = read(STDIN_FILENO, &ch, 1);
  if (n != 1) {
    return -1;
  }
  return (int)ch;
}

// Reads one more byte if it arrives within timeout_ms; -1 if none.
static int read_byte_timeout(int timeout_ms) {
  fd_set set;
  FD_ZERO(&set);
  FD_SET(STDIN_FILENO, &set);
  struct timeval tv;
  tv.tv_sec = timeout_ms / 1000;
  tv.tv_usec = (timeout_ms % 1000) * 1000;
  int rv = select(STDIN_FILENO + 1, &set, NULL, NULL, &tv);
  if (rv <= 0) {
    return -1;
  }
  return read_one_byte();
}

#define ESC_TIMEOUT_MS 50

// The key's name as a fresh string. A refused copy ends the run, since NULL
// means the end of the input [MEM-REFUSED-STOP].
static char *key_named(const char *name) {
  return osp_alloc_checked(strdup(name), "termReadKey", strlen(name) + 1);
}

// term_read_key reads one keystroke and returns a human-readable name as a
// freshly allocated string ("Up"/"Enter"/"Esc"/"Ctrl-C"/literal char), or NULL
// on EOF/error.
char *term_read_key(void) {
  int ch = read_one_byte();
  if (ch < 0) {
    return NULL;
  }

  switch (ch) {
  case '\r':
  case '\n':
    return key_named("Enter");
  case 0x7f:
  case 0x08:
    return key_named("Backspace");
  case '\t':
    return key_named("Tab");
  case 0x03:
    return key_named("Ctrl-C");
  default:
    break;
  }

  if (ch == 0x1b) {
    int b1 = read_byte_timeout(ESC_TIMEOUT_MS);
    if (b1 < 0) {
      return key_named("Esc");
    }
    if (b1 == '[' || b1 == 'O') {
      int b2 = read_byte_timeout(ESC_TIMEOUT_MS);
      switch (b2) {
      case 'A': return key_named("Up");
      case 'B': return key_named("Down");
      case 'C': return key_named("Right");
      case 'D': return key_named("Left");
      case 'H': return key_named("Home");
      case 'F': return key_named("End");
      default:
        break;
      }
      if (b2 >= '0' && b2 <= '9') {
        int b3 = read_byte_timeout(ESC_TIMEOUT_MS); // consume trailing '~'
        (void)b3;
        switch (b2) {
        case '3': return key_named("Delete");
        case '5': return key_named("PageUp");
        case '6': return key_named("PageDown");
        default:
          break;
        }
      }
    }
    return key_named("Esc");
  }

  char buf[2] = {(char)ch, '\0'};
  return key_named(buf);
}

// Writes `s` for `op`: 0, or -1 once standard output refused it.
static int64_t term_write(const char *op, const char *s) {
  static const char *const REASONS[] = {"standard output refused the write"};
  bool written = fputs(s, stdout) != EOF && fflush(stdout) == 0;
  return OSP_IO_STATUS(op, "terminal", REASONS, written ? 0 : -1);
}

int64_t term_clear(void) { return term_write("termClear", ANSI_CLEAR); }
int64_t term_hide_cursor(void) { return term_write("termHideCursor", ANSI_HIDE_CURSOR); }
int64_t term_show_cursor(void) { return term_write("termShowCursor", ANSI_SHOW_CURSOR); }

int64_t term_move_cursor(int64_t row, int64_t col) {
  if (row < 1) {
    row = 1;
  }
  if (col < 1) {
    col = 1;
  }
  char move[64];
  snprintf(move, sizeof(move), "\x1b[%lld;%lldH", (long long)row, (long long)col);
  return term_write("termMoveCursor", move);
}

#else // _WIN32 - the symbols exist everywhere, and each says that it does nothing here.

static int64_t unsupported(const char *op) {
  osp_io_error_text(op, "terminal", "not supported on Windows");
  return -1;
}

int64_t term_raw_mode(int64_t on) {
  (void)on;
  return unsupported("termRawMode");
}
int64_t term_cols(void) { return unsupported("termCols"); }
int64_t term_rows(void) { return unsupported("termRows"); }
char *term_read_key(void) {
  (void)unsupported("termReadKey");
  return NULL;
}
int64_t term_clear(void) { return unsupported("termClear"); }
int64_t term_hide_cursor(void) { return unsupported("termHideCursor"); }
int64_t term_show_cursor(void) { return unsupported("termShowCursor"); }
int64_t term_move_cursor(int64_t row, int64_t col) {
  (void)row;
  (void)col;
  return unsupported("termMoveCursor");
}

#endif
