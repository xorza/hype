#pragma once
#include "base/arena.h"
#include "driver/host.h"
#include "runtime.h"
#include "sema/machine/interpret.h"
#include "sema/machine/storage.h"
#include "sema/program/program.h"
#include "source/text.h"
#include <string.h>

typedef enum {
    IO_OK = 0,
    IO_NOT_PERMITTED = 1,
    IO_NOT_FOUND = 2,
    IO_FAILED = 5,
    IO_BAD_FILE = 9,
    IO_NO_ACCESS = 13,
    IO_BAD_ADDRESS = 14,
    IO_EXISTS = 17,
    IO_NOT_FOLDER = 20,
    IO_IS_FOLDER = 21,
    IO_INVALID = 22,
    IO_TOO_MANY = 24,
    IO_NO_SPACE = 28,
    IO_PIPE = 32,
    IO_NO_MORE = 33,
    IO_NAME_TOO_LONG = 36,
    IO_UNKNOWN = 37
} CallError;
typedef struct FileSlot FileSlot;
typedef struct {
    Storage *storage;
    Program *program;
    HostArguments arguments;
    HostRuntime host;
    FileSlot *files;
    Scratch scratch;
    char *room;
    CallError error;
    Word mac_error;
    uint32_t last_error;
    Buffer command_line, variables;
} System;

/* What is open to be asked of and not to be read, and where the listing of a folder has come to. */
typedef struct {
    const char *path;
    Directory entries;
    size_t next;
} OpenPath;
typedef enum { MAKE_DIRECTORY, DELETE_FILE } PathOperation;

static inline bool named(External call, const char *name, size_t arity) {
    return call.arity == arity && !strcmp(call.function->name, name);
}
static inline bool returns_integer(External call, const char *type) {
    return call.function->result.name && !strcmp(call.function->result.name, type);
}
static inline bool refused(const System *io) {
    return io->error || io->storage->fault;
}
static inline uint64_t fail_call(System *io, CallError error) {
    if (!io->error) {
        io->error = error;
    }
    return 0;
}
static inline uint64_t number(System *io, Word arg) {
    return arg.address ? fail_call(io, IO_UNKNOWN) : arg.bits;
}
static inline uint64_t elapsed_ns(const System *io) {
    return host_times().elapsed_ns - io->host.started_ns;
}
void start_system(System *io, Cells state);
Word give_bytes(Storage *s, Text bytes, size_t alignment);
void append_wide(Buffer *out, const char *str);
void fill_bytes(System *io, Word dest, Text bytes);
void fill_number(System *io, Word dest, size_t size, uint64_t bits);
void fill_time(System *io, Word dest, UnixTime time);
const char *posix_path(System *io, Word arg);
const char *real_path(System *io, const char *path);
uint64_t inspect_path(System *io, const char *path);
const char *inspected_path(System *io, uint64_t file);
uint64_t open_folder(System *io, const char *path);
/* Reads the names of an open folder, to be given from the first on. */
void list_folder(System *io, uint64_t file);
/* The name that comes next, or none. */
const char *next_name(System *io, uint64_t file);
/* What Linux and macOS tell of a name beside it, the first four bits of a mode: a link where what
 * it leads to is not there. */
unsigned posix_kind(System *io, uint64_t file, const char *name);
void pass_name(System *io, uint64_t file);
uint64_t open_file(System *io, const char *path, OpenMode mode);
uint64_t posix_open(System *io, const char *path, uint64_t flags, uint64_t mode);
bool change_path(System *io, const char *path, PathOperation op);
bool path_info(System *io, const char *path, HostInfo *info);
bool file_info(System *io, uint64_t number, HostInfo *info);
/* Leaves nothing of a file that is open. */
bool empty_file(System *io, uint64_t file);
bool close_file(System *io, uint64_t file);
uint64_t read_file(System *io, const Word *args);
uint64_t write_bytes(System *io, const Word *args);
bool linux_call(System *io, const Word *args, Word *result);
bool mac_call(System *io, External call, Word *result);
bool windows_call(System *io, External call, Word *result);
