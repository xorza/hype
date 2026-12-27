#pragma once
#include "host.h"

typedef struct {
    HostCommand start;
    const char *folder;
    Text input;
} Launch;
typedef struct {
    Buffer kept;
    size_t dropped;
} Capture;
typedef struct Running Running;
typedef struct {
    Running *active;
    Capture output, error;
    Ended end;
    int problem;
} Child;

size_t host_parallelism(void);
void host_start(Arena *arena, Child *child, Launch launch);
void host_events(Arena *scratch, Child *jobs, size_t count, uint64_t until_ns);
void host_stop(Child *child);
void capture_add(Capture *capture, Text bytes);
Text captured(Arena *arena, const Capture *capture);
