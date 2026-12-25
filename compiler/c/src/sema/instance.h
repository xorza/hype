#pragma once
#include "hir.h"

Generics fresh_arguments(Arena *arena, Generics parameters);
const Argument *argument_for(Generics g, const Parameter *param);
const char *symbol_name(Arena *arena, const Function *f, const Checked *program);
typedef enum { TYPE_DIAGNOSTIC, TYPE_SYMBOL } TypeNaming;
const char *qualified_type(Arena *arena, const Checked *checked, Type type, TypeNaming naming);
const char *instance_name(Arena *arena, const char *name, Generics g);
Type substitute(Arena *arena, Generics g, Type pattern);
void infer(Generics g, Type pattern, Type actual);
void infer_arguments(Generics g, Generics from, Generics to);
bool inferred(Generics g);
bool same_argument(Argument a, Argument b);
bool same_arguments(Generics a, Generics b);
uint32_t argument_types(Generics g);
Type materialize_argument(Arena *arena, Type type);
Type reserve_instance(Arena *arena, Record *master, Generics args);
Type record_instance(Arena *arena, Record *master, Generics args);
void fill_instances(Arena *arena, Record *master);
Function *function_instance(Arena *arena, Function *master, Generics args);
Generics substitute_arguments(Arena *arena, Generics g, Generics original);
