#pragma once
#include "sema/program.h"

const char *shown(const char *path);
const char *shorten(const Program *program, const char *path, const char *real);
const char *folder_above(Arena *arena, const char *real);
const char *folder_at(const Program *program, const char *folder, const char *path);
