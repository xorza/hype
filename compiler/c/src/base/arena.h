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
    size_t kept;
} Arena;

void *arena_take(Arena *arena, size_t count, size_t size);
typedef struct {
    Chunk *head;
    size_t remaining, kept;
} ArenaMark;
ArenaMark arena_mark(const Arena *arena);
// What is made from here on stays: no mark set before goes back any more.
void arena_keep(Arena *arena);
void arena_rewind(Arena *arena, ArenaMark mark);
void arena_clear(Arena *arena);
void arena_adopt(Arena *to, Arena *from);
#define NEW(arena, type, count) arena_take((arena), (count), sizeof(type))
