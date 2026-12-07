#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "test.h"

void test_init_finode_map() {
  init_finode_map();
  assert(finode_map != NULL);
}

void test_insert_finode_entry() {
  init_finode_map();

  finode_t finode = {.ino = 123, .maj = 8, .min = 1, .ino_generation = 1};
  insert_finode_entry(finode, "/test/file");

  finode_map_entry_t key = {finode, NULL};
  const finode_map_entry_t *entry = btree_get(finode_map, &key);
  assert(entry != NULL);
  assert(entry->finode.ino == 123);
  assert(strcmp(entry->filename, "/test/file") == 0);

  // The same path again keeps the stored filename.
  const char *stored_filename = entry->filename;
  insert_finode_entry(finode, "/test/file");
  entry = btree_get(finode_map, &key);
  assert(entry->filename == stored_filename);

  // A moved file takes its new filename.
  insert_finode_entry(finode, "/test/moved");
  entry = btree_get(finode_map, &key);
  assert(btree_count(finode_map) == 1);
  assert(strcmp(entry->filename, "/test/moved") == 0);
}

void test_finode_map() {
  test_init_finode_map();
  test_insert_finode_entry();
}