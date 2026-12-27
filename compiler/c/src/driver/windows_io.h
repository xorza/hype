#pragma once
#include "host.h"
#include <windows.h>

bool win_error(DWORD error);
bool win_path_error(wchar_t *path, DWORD error);
char *win_utf8(Arena *arena, const wchar_t *str);
wchar_t *win_path(Arena *arena, const char *path);
wchar_t *win_full_name(Arena *arena, const char *path);
