#pragma once
#include <setjmp.h>
#include <stddef.h>

// What all arenas of a process take from, and what they took up to now.
typedef struct {
    jmp_buf exhausted;
    size_t blocks, bytes;
    // The bytes that the arenas have of the system, and the most that they had at once.
    size_t held, held_max;
} Memory;
typedef struct Chunk Chunk;
typedef struct {
    Chunk *head;
    Memory *memory;
} Arena;
// One that holds nothing lasting, so what was made in it since a mark can be taken back.
typedef struct {
    Arena arena;
} Scratch;

void *arena_take(Arena *arena, size_t count, size_t size);
void arena_clear(Arena *arena);
void arena_adopt(Arena *to, Arena *from);
typedef struct {
    Chunk *head;
    size_t remaining;
} ScratchMark;
ScratchMark scratch_mark(const Scratch *scratch);
void scratch_rewind(Scratch *scratch, ScratchMark mark);
#define NEW(arena, type, count) arena_take((arena), (count), sizeof(type))
