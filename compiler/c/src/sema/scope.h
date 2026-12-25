#pragma once
#include "hir.h"

struct Item {
    const char *name;
    const Token *at;
    Module *module;
    const Node *node;
    union {
        Function *function;
        Constant *constant;
        Trait *trait;
        Record *record;
    } value;
    Item *next;
};

typedef struct Guard Guard;
struct Scope {
    Checked *checked;
    Guard *guards;
    Package *package;
    const LangItems *lang;
    Item *first;
    Item *slots;
    size_t capacity;
};

void resolve(Checked *checked);
const Item *item_named(const Module *module, const char *name);
const Item *lookup_item(Module *here, const Node *path);
void check_name(Syntax *s, const Token *at, const char *name);
void redeclared(Syntax *s, const Token *at, const char *name, const Token *previous);
Tag exposed_by(Module *module, const Node *item, Tag outer);
void check_exposure(Module *from, const Token *at, Tag exposed, const Item *item);
bool visible_from(const Module *from, const Module *owner, const Node *item);
void check_default_visibility(Module *from, const Node *site, const Module *owner,
                              const Member *field);
void check_visibility(Module *from, const Token *at, const Module *owner, const Node *item,
                      const Token *declared);
