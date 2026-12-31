#pragma once
#include "base/arena.h"
#include "driver/files.h"
#include "sema/program/program.h"
#include "source/text.h"

// The folder that a command names. False where nothing is there, which is told.
bool folder_asked(const Files *files, const char *path, Folder *folder, Buffer *told);
// The folder that `path`, written in a file of `from`, leads to. Its `real` is null where that is
// nothing, as `errno` says.
Folder folder_reached(const Files *files, const Folder *from, const char *path);
// The folder at `real`, some way above another. `written` is a path to it.
Folder folder_shown_as(const Files *files, const char *written, const char *real);
// Whether two are one folder. Of two that lead to nothing, those that are written alike are.
bool same_folder(const Folder *a, const Folder *b);
// The folder above a real path, or the root itself.
const char *folder_above(Arena *arena, const char *real);
// The path of a file in a folder.
const char *file_in(const Files *files, const Folder *folder, const char *name);
