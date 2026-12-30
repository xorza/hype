#pragma once
#include "sema/mir/mir.h"

enum { ASYNC_STATE_BYTES = 4, GIVEN_BYTES_MAX = 32, SAVED_BYTES_MAX = 64 };

typedef struct {
    size_t offset;
    // A parameter that is lent lies with the caller, and its address at `offset`: for the whole
    // run, or until the run has read it, which it does first.
    enum { ON_STACK, IN_FRAME, SAVED, INDIRECT_PARAM, INDIRECT_ON_STACK } storage;
} Spot;

typedef struct {
    BasicBlock *block;
    size_t callee, words;
    // A borrowed argument stays where the caller moved it from, or in a copy at this offset.
    size_t *copies;
    size_t *saved, saved_count;
} Wait;

typedef struct RunFrame {
    Layout layout;
    Spot *locals;
    Wait *waits;
    size_t wait_count;
} RunFrame;

bool names_room(Type type);
bool holds_room(const Mir *mir);
bool extend_frame(Layout *layout, Layout part, size_t *offset);
bool lent_to_run(Type type);
size_t param_offset(const Binding *params, size_t index);
size_t result_offset(Type result);
void lay_out_frames(Checked *checked);
