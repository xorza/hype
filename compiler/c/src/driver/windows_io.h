#pragma once
#include "base/arena.h"
#include <windows.h>

bool win_error(DWORD error);
bool win_path_error(wchar_t *path, DWORD error);
// Half a surrogate pair, which Windows lets stand alone, is the three bytes UTF-8 would have for it
// if it had any: no text is lost, and `utf8_valid` tells that it is none.
char *win_utf8(Arena *arena, const wchar_t *str);
wchar_t *win_path(Arena *arena, const char *path);
wchar_t *win_full_name(Arena *arena, const char *path);
