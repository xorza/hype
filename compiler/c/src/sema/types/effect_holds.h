#pragma once
#include "sema/check/effects.h"

typedef enum { MAY_CALL, HAS_PARAMETER } EffectQuery;
bool holds_value(const Function *body, Type type, EffectQuery query);
bool declares_effect(const Function *f, const Trait *effect);

typedef struct EffectHold EffectHold;
struct EffectHold {
    // An enclosing region leads to the value at 'of'. A type parameter has no region of its own.
    size_t region, of;
    const EffectHold *next;
};

const EffectHold *effect_holds(Arena *arena, const Function *body, const Trait *effect, Type type);
