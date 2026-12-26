#pragma once
#include "command.h"
#include "sema/program.h"

typedef struct Request Request;
struct Request {
    const char *folder;
    Request *next;
};
bool packages_for(Program *program, const Command *command, Request **out);
const char *destination(Program *program, const Package *package);
Module **module_add(Module **tail, Syntax syntax, const char *name, Text source);
void append_package(Program *program, Package *p);
bool order_packages(Program *program);
void embed_core(Program *program);
bool load_packages(Program *program, const Request *requests);
bool report_errors(Program *program);
