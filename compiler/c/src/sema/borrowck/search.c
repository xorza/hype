#include "search.h"
#include "base/arena.h"
#include "loans.h"
#include "sema/mir/mir.h"
#include <assert.h>
#include <string.h>

Search new_search(const Loans *loans) {
    Met *met = NEW(loans->scratch, Met, loans->region_count);
    memset(met, 0, loans->region_count * sizeof(Met));
    return (Search){.met = met, .walk = 1};
}

void forget(Search *s) {
    ++s->walk;
    s->first = s->last = NULL;
}
bool has_met(const Search *s, const Lifetime *region) {
    return s->met[region->id].walk == s->walk;
}
const Lifetime *next_met(const Search *s, const Lifetime *region) {
    assert(has_met(s, region));
    return s->met[region->id].next;
}
const Lifetime *met_from(const Search *s, const Lifetime *region) {
    assert(has_met(s, region));
    return s->met[region->id].from;
}
const Instruction *met_by(const Search *s, const Lifetime *region) {
    assert(has_met(s, region));
    return s->met[region->id].by;
}

static void meet(Search *s, const Lifetime *region, const Lifetime *from, const Instruction *by) {
    if (has_met(s, region)) {
        return;
    }
    s->met[region->id] = (Met){.walk = s->walk, .by = by, .from = from};
    if (s->last) {
        s->met[s->last->id].next = region;
    } else {
        s->first = region;
    }
    s->last = region;
}

void reach(Search *s, const Lifetime *start, const bool *through) {
    forget(s);
    meet(s, start, NULL, NULL);
    for (const Lifetime *p = start; p; p = next_met(s, p)) {
        if (through && p->slot != SIZE_MAX && !through[p->slot]) {
            continue;
        }
        for (const Constraint *link = p->first; link; link = link->next) {
            meet(s, link->shorter, p, link->at);
        }
    }
}

void add_promised(Search *s, const Lifetime *start) {
    if (has_met(s, start)) {
        return;
    }
    meet(s, start, NULL, NULL);
    for (const Lifetime *p = start; p; p = next_met(s, p)) {
        for (const Constraint *link = p->guarantees; link; link = link->next) {
            meet(s, link->shorter, p, link->at);
        }
    }
}
void reach_promised(Search *s, const Lifetime *start) {
    forget(s);
    add_promised(s, start);
}
