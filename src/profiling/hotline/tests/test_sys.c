#include <assert.h>
#include <string.h>

#include "test.h"

// The finode uses the line's device (hex) and inode number (decimal), with generation 0.
static void test_parse_maps_line_reads_finode_from_line() {
  uint64_t start, end, offset;
  finode_t finode = {.ino_generation = 1};  // nonzero, so the check below shows it's reset
  char path[4096];

  assert(parse_maps_line("7f12a000-7f12c000 r-xp 00002000 103:02 1234567  /lib/libc.so.6\n",
                         &start, &end, &offset, &finode, path));
  assert(start == 0x7f12a000 && end == 0x7f12c000 && offset == 0x2000);
  assert(finode.maj == 0x103 && finode.min == 0x2 && finode.ino == 1234567);
  assert(finode.ino_generation == 0);
  assert(strcmp(path, "/lib/libc.so.6") == 0);
}

// An unnamed anonymous mapping has no path field.
static void test_parse_maps_line_without_path() {
  uint64_t start, end, offset;
  finode_t finode;
  char path[4096];

  assert(!parse_maps_line("7f12c000-7f12e000 rw-p 00000000 00:00 0\n", &start, &end, &offset,
                          &finode, path));
}

void test_sys() {
  test_parse_maps_line_reads_finode_from_line();
  test_parse_maps_line_without_path();
}
