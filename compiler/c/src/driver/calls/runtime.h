#pragma once
#include "driver/host.h"

typedef struct {
    intptr_t value;
} HostFile;

typedef struct {
    bool write, create, truncate, append, executable;
} OpenMode;

typedef struct {
    int64_t seconds;
    uint32_t ns;
} UnixTime;

typedef struct {
    enum { MODE_DIRECTORY = 0040000, MODE_REGULAR = 0100000, MODE_OTHER = 0020000 } mode;
    uint64_t size;
    UnixTime modified;
} HostInfo;

typedef struct {
    char *const *environment;
    uint64_t started_ns;
    void *case_mapping;
} HostRuntime;

bool start_runtime(HostRuntime *runtime, Arena *arena);
void end_runtime(HostRuntime *runtime);
uint16_t uppercase_unit(const HostRuntime *runtime, uint16_t unit);
const char *from_posix(const char *path);
const char *to_posix(Arena *arena, const char *path);
HostFile host_stream(unsigned file);
bool host_open(Arena *arena, const char *path, OpenMode mode, HostFile *out);
void host_close(HostFile file);
bool host_read(HostFile file, char *room, size_t capacity, size_t *read_count);
bool host_write(HostFile file, Text bytes);
/* Leaves nothing of a file that is open. */
bool host_empty(HostFile file);
bool host_mkdir(Arena *arena, const char *path);
bool host_remove(Arena *arena, const char *path);
bool host_info(Arena *arena, const char *path, HostInfo *info);
bool host_file_info(HostFile file, HostInfo *info);
uint64_t monotonic_ns(void);
UnixTime wall_clock(void);
