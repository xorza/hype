#pragma once
#include "source/text.h"
typedef enum { PATH_MISSING, PATH_FILE, PATH_DIRECTORY, PATH_ERROR } PathKind;
typedef struct {
    const char *text;
} FileName;
typedef struct {
    FileName *names;
    size_t count;
} Directory;
PathKind path_kind(const char *path);
const char *canonical(Arena *arena, const char *path);
bool directory_read(Arena *arena, const char *path, Directory *dir);
void system_error(Buffer *out, int number);
typedef enum { SOURCE_FILE, EXECUTABLE_FILE } FileMode;
bool write_file(Arena *arena, const char *path, Text bytes, FileMode mode);
