#pragma once
#include "host.h"
#include "input.h"
#include "sema/program.h"

// The files a program is read from: those of the disk, or, where the standard input gave some,
// these alone in the current folder and those of the disk outside it.

// Takes the files that the standard input has. False where it has none, which is told.
bool take_given(Program *program);

// As `read_text`, `path_kind`, `canonical` and `directory_read` are of the disk.
InputError source_text(const Program *program, const char *path, Buffer *out);
PathKind source_kind(const Program *program, const char *path);
const char *source_real(const Program *program, const char *path);
bool source_folder(const Program *program, const char *path, Directory *dir);
