#pragma once
#include "system.h"
#include <string.h>

typedef struct {
    Directory entries;
    size_t next;
} Folder;
typedef struct {
    const Function *function;
    const Word *args;
    size_t arity;
} External;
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
    return monotonic_ns() - io->host.started_ns;
}
Word give_bytes(Storage *s, Text bytes, size_t alignment);
void append_wide(Buffer *out, const char *str);
void fill_bytes(System *io, Word dest, Text bytes);
void fill_number(System *io, Word dest, size_t size, uint64_t bits);
void fill_time(System *io, Word dest, UnixTime time);
const char *posix_path(System *io, Word arg);
const char *real_path(System *io, const char *path);
uint64_t inspect_path(System *io, const char *path);
const char *inspected_path(System *io, uint64_t file);
uint64_t read_folder(System *io, const char *path);
Folder *opened_folder(System *io, uint64_t file);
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
