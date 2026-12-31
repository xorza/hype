#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"

// Whether a value of the type holds one of a type parameter that `body` writes.
bool holds_written(const Function *body, Type type);
bool declares_effect(const Function *f, const Trait *effect);

typedef struct EffectHold EffectHold;
struct EffectHold {
    // An enclosing region leads to the value at 'of'. A type parameter has no region of its own.
    size_t region, of;
    const EffectHold *next;
};

const EffectHold *effect_holds(Arena *arena, const Function *body, const Trait *effect, Type type);

bool names_effect(const Effects *effects, const Trait *effect);
