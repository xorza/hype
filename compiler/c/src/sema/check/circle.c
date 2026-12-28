#include "circle.h"
#include "sema/check/comptime.h"
#include <assert.h>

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
static bool named_before(Step a, Step b) {
    return a.module == b.module ? a.at->first < b.at->first : a.module->index < b.module->index;
}
void note_circle(Checked *checked, Step first) {
    if (checked->circles_refused) {
        tell_circular(first.module->syntax, first.item, first.at);
        return;
    }
    Constant *value = first.item->value.constant;
    if (!value->circle) {
        value->circle = NEW(checked->program->arena, Circle, 1);
        *value->circle = (Circle){.first = first, .next = checked->circles};
        checked->circles = value->circle;
    } else if (named_before(first, value->circle->first)) {
        value->circle->first = first;
    }
}
void tell_circles(Checked *checked) {
    checked->circles_refused = true;
    for (const Circle *circle = checked->circles; circle; circle = circle->next) {
        const Step first = circle->first;
        tell_circular(first.module->syntax, first.item, first.at);
    }
}
static Step first_declared(const Checked *checked, const Computing *v, Step closing) {
    for (const Computing *inner = checked->computing; inner != v; inner = inner->outer) {
        if (declared_before(inner->step.item, closing.item)) {
            closing = inner->step;
        }
    }
    return closing;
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
// Whether what needs the value `v` through a field of `record` is reached by nothing but own bodies
// from that of `v`. What is wrong with those may be all there is to tell, so `circle` is held.
static bool hold_circle(const Checked *checked, Computing *v, Record *record, Step first) {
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
    Circle *held = NEW(checked->program->arena, Circle, 1);
    *held = (Circle){.first = first, .next = v->circles, .direct = v == checked->computing};
    v->circles = held;
    v->named_here = v->named_here || v == checked->computing;
    return true;
}
bool awaits_value(const Checked *checked, const Record *record) {
    return record->state == LAYING_OUT && !record->invalid_fields &&
           record->read_in != checked->computing;
}
bool field_cycle(Checked *checked, Record *record) {
    assert(awaits_value(checked, record));
    record->incomplete = true;
    Computing *v = computed_within(checked, record->read_in);

    const Step circle = first_declared(checked, v, v->step);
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

    note_circle(checked, first_declared(checked, v, v->step));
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
    const Step closing = {.item = item, .module = c->module, .at = at};
    const Step circle = first_declared(c->checked, v, closing);
    if (!c->layout || !hold_circle(c->checked, v, c->layout, circle)) {
        note_circle(c->checked, circle);
    }
}
