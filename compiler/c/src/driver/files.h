#pragma once
#include "base/arena.h"
#include "driver/host.h"
#include "source/text.h"
#include "syntax/token.h"

// The one way to the files that a program is read from: those of the disk, or, where the standard
// input gave some, these alone in the current folder and those of the disk outside it.
typedef struct {
    Arena *arena;
    // What the standard input gave, or null.
    const struct Given *given;
    FileCounts *counts;
} Files;

// Appends what is wrong with `path`, or by null what `errno` says of it, and gives false. Either
// may hold a character that drives the terminal.
bool path_error(Buffer *told, const char *path, const char *reason);

// Takes the files that the standard input has. False where it has none, which is told.
bool take_given(Files *files, Buffer *told);

// As `path_kind`, `canonical` and `directory_read` are of the disk.
PathKind source_kind(const Files *files, const char *path);
const char *source_real(const Files *files, const char *path);
bool source_folder(const Files *files, const char *path, Directory *dir);
typedef enum {
    SOURCE_READ,
    // Nothing is there.
    SOURCE_MISSING,
    // What is there is no text, or the system does not give it.
    SOURCE_UNREADABLE
} SourceRead;
// Reads a file to be parsed, and tells why where it cannot.
SourceRead source_read(const Files *files, const char *path, Syntax *syntax, Buffer *told);
// Reads a file of `assets/`, whatever it holds. False where it cannot, which is told.
bool source_bytes(const Files *files, const char *path, Text *bytes, Buffer *told);
