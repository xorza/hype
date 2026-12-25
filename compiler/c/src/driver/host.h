#pragma once
#include "source/text.h"
#include <stdio.h>
typedef enum { PATH_MISSING, PATH_FILE, PATH_DIRECTORY, PATH_ERROR } PathKind;
typedef struct {
    const char *text;
} FileName;
typedef struct {
    FileName *names;
    size_t count, capacity;
} Directory;
typedef struct {
    int count;
    char **values;
} HostArguments;
HostArguments host_arguments(Arena *arena, int argc, char **argv);
const char *host_path(Arena *arena, const char *path);
FILE *open_input(Arena *arena, const char *path);
PathKind path_kind(Arena *arena, const char *path);
void directory_add(Arena *arena, Directory *dir, const char *name);
bool directory_entries(Arena *arena, const char *path, Directory *dir);
const char *absolute_path(Arena *arena, const char *path);
const char *canonical(Arena *arena, const char *path);
bool directory_read(Arena *arena, const char *path, Directory *dir);
void system_error(Buffer *out, int number);
typedef enum { SOURCE_FILE, EXECUTABLE_FILE } FileMode;
bool write_file(Arena *arena, const char *path, Text bytes, FileMode mode);
