#include "circle.h"
#include "sema/check/comptime.h"
#include <assert.h>

Step step_to(const Checker *c, const Item *item, const Node *at) {
    Step step = {.item = item, .module = c->module, .at = at};
    if (c->layout) {
        assert(c->checked->reading);
        step.layout = c->layout;
        step.held_by = record_type(c->checked->reading);
    }
    return step;
}
void tell_circular(Syntax *syntax, const Item *item, const Node *at) {
    Constant *constant = item->value.constant;
    if (constant->circular_told) {
        return;
    }
    constant->circular_told = true;
    diagnose(syntax,
             (Problem){.span = span_of(at),
                       .text = combine(syntax->arena, "`", item->name, "` needs its own value"),
                       .note_file = &item->module->syntax->file,
                       .note_span = item->at->span,
                       .note = "declared here"});
}
static const Step *before(const Checked *checked, Step step, const Step *next) {
    Step *kept = NEW(checked->program->arena, Step, 1);
    *kept = step;
    kept->next = next;
    return kept;
}
// The first declared of those that need each other, which is told of wherever the circle is
// entered. None where one is needed through a field that is refused.
static const Step *first_declared(const Checked *checked, Circle circle) {
    const Step *first = circle.steps;
    for (const Step *step = first; step; step = step->next) {
        if (step->layout && !holds_by_value(checked->program->arena, step->held_by, step->layout)) {
            return NULL;
        }
        if (declared_before(step->item, first->item)) {
            first = step;
        }
    }
    return first;
}
void note_circle(Checked *checked, Circle circle) {
    if (checked->circles_refused) {
        const Step *first = first_declared(checked, circle);
        if (first) {
            tell_circular(first->module->syntax, first->item, first->at);
        }
        return;
    }
    Circle *kept = NEW(checked->program->arena, Circle, 1);
    *kept = circle;
    kept->next = checked->circles;
    checked->circles = kept;
}
static bool named_before(const Step *a, const Step *b) {
    return a->module == b->module ? a->at->first < b->at->first
                                  : a->module->index < b->module->index;
}
void tell_circles(Checked *checked) {
    checked->circles_refused = true;
    for (Circle *circle = checked->circles; circle; circle = circle->next) {
        circle->told = first_declared(checked, *circle);
    }
    // Each at the first place in the source that names it in a circle.
    for (const Circle *circle = checked->circles; circle; circle = circle->next) {
        const Step *first = circle->told;
        if (!first || first->item->value.constant->circular_told) {
            continue;
        }
        for (const Circle *other = circle->next; other; other = other->next) {
            if (other->told && other->told->item == first->item &&
                named_before(other->told, first)) {
                first = other->told;
            }
        }
        tell_circular(first->module->syntax, first->item, first->at);
    }
}

// Those that wait on each other within `v`, each named by the one before.
static const Step *steps_within(const Checked *checked, const Computing *v) {
    const Step *steps = NULL;
    for (const Computing *inner = checked->computing; inner != v; inner = inner->outer) {
        steps = before(checked, inner->step, steps);
    }
    return steps;
}
// The first that was begun as `outer` was being computed: what was begun then, and is not done,
// waits on it.
static Computing *computed_within(const Checked *checked, const Computing *outer) {
    Computing *v = checked->computing;
    while (v->outer != outer) {
        v = v->outer;
    }
    return v;
}
Circle circle_through(const Checked *checked, const Computing *v, Type held_by) {
    Step closing = v->step;
    closing.held_by = held_by;
    if (held_by.kind == UNKNOWN) {
        // The name for a type that names it is what is needed, and no field.
        closing.layout = NULL;
    }
    return (Circle){.steps = before(checked, closing, steps_within(checked, v))};
}

static void hold(const Checked *checked, Computing *v, Circle circle) {
    Circle *held = NEW(checked->program->arena, Circle, 1);
    *held = circle;
    held->next = v->circles;
    v->circles = held;
}
// Whether what needs the value `v` through a field of `record` is reached by nothing but own bodies
// from that of `v`. What is wrong with those may be all there is to tell, so `circle` is held.
static bool hold_circle(const Checked *checked, Computing *v, Record *record, Circle circle) {
    for (const Computing *inner = checked->computing;; inner = inner->outer) {
        if (!inner->own_body) {
            return false;
        }
        if (inner == v) {
            break;
        }
    }
    for (Computing *inner = checked->computing; inner != v; inner = inner->outer) {
        inner->needs_outer = true;
    }
    if (!v->needed) {
        v->needed = record;
    }
    hold(checked, v, circle);
    v->named_here = v->named_here || v == checked->computing;
    return true;
}
bool reads_name(const Checked *checked) {
    return checked->naming && checked->naming->read_in == checked->computing;
}
// Keeps of those from `v` on that they need `awaited`, which waits on `v`.
static void await(const Checked *checked, const Computing *v, Awaited awaited) {
    for (Computing *inner = checked->computing; inner != v->outer; inner = inner->outer) {
        Awaited *kept = NEW(checked->program->arena, Awaited, 1);
        *kept = awaited;
        inner->awaited = kept;
        inner->names_awaiting = false;
        awaited.steps = before(checked, inner->step, awaited.steps);
    }
}
bool awaits_value(const Checked *checked, const Record *record) {
    return record->state == READING && record->read_in != checked->computing;
}
bool field_cycle(Checked *checked, Record *record, Type held_by) {
    assert(awaits_value(checked, record));
    Computing *v = computed_within(checked, record->read_in);
    await(checked, v, (Awaited){.record = record, .held_by = held_by});
    const Circle circle = circle_through(checked, v, held_by);
    if (hold_circle(checked, v, record, circle)) {
        return false;
    }
    note_circle(checked, circle);
    return true;
}
bool name_cycle(Checked *checked, const Constant *name) {
    if (checked->computing == name->read_in) {
        return false;
    }
    const Computing *v = computed_within(checked, name->read_in);
    await(checked, v, (Awaited){.name = name});
    note_circle(checked, circle_through(checked, v, unknown_type()));
    return true;
}
void value_cycle(Checker *c, const Item *item, const Node *at) {
    Computing *v = c->checked->computing;
    while (v->step.item != item) {
        v = v->outer;
    }
    if (!c->layout) {
        c->checked->computing->names_circular = true;
    }
    const Circle circle = {
        .steps = before(c->checked, step_to(c, item, at), steps_within(c->checked, v))};
    if (!c->layout || !hold_circle(c->checked, v, c->layout, circle)) {
        note_circle(c->checked, circle);
    }
}
static void bring(const Checked *checked, const Constant *constant, Module *module,
                  const Node *at) {
    Brought *brought = NEW(checked->program->arena, Brought, 1);
    *brought = (Brought){
        .constant = constant, .module = module, .at = at, .next = checked->naming->brought};
    checked->naming->brought = brought;
}
void name_brought(Checker *c, const Constant *name) {
    Checker within = *c;
    for (const Brought *brought = name->brought; brought; brought = brought->next) {
        within.module = brought->module;
        name_awaiting(&within, brought->constant, brought->at);
    }
}
void name_awaiting(Checker *c, const Constant *constant, const Node *at) {
    const Awaited *awaited = constant->awaited;
    if (!awaited ||
        (awaited->name ? awaited->name->state != EVALUATING : awaited->record->state != READING)) {
        return;
    }
    if (reads_name(c->checked)) {
        bring(c->checked, constant, c->module, at);
    }
    Computing *computing = c->checked->computing;
    Step step = step_to(c, constant->item, at);
    if ((awaited->name ? awaited->name->read_in : awaited->record->read_in) == computing) {
        if (awaited->name) {
            step.layout = NULL;
            note_circle(c->checked, (Circle){.steps = before(c->checked, step, awaited->steps)});
        } else if (c->layout) {
            step.held_by = awaited->held_by;
            note_circle(c->checked, (Circle){.steps = before(c->checked, step, awaited->steps)});
        }
    } else if (!computing->awaited) {
        Awaited *through = NEW(c->arena, Awaited, 1);
        *through = *awaited;
        through->steps = before(c->checked, step, awaited->steps);
        computing->awaited = through;
        computing->names_awaiting = true;
    }
}
