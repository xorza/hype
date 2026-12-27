#pragma once
#include "command.h"
#include "sema/program.h"

typedef struct Request Request;
struct Request {
    const char *folder;
    Package *package;
    Request *next;
};
typedef struct {
    Request *requests;
    Source workspace;
} Selection;
Text core_version(void);
const char *shown_folder(const char *path);
bool file_problem(Program *program, const char *path, const char *reason);
bool read_modules(Program *program, Package *package);
Source unmarked(Arena *arena, Source file);
bool read_source(Program *program, const char *path, Syntax *s);
bool packages_for(Program *program, const Command *command, Selection *selection);
const char *destination(Program *program, const Package *package);
void append_package(Program *program, Package *p);
bool order_packages(Program *program);
void embed_core(Program *program);
bool load_packages(Program *program, Request *requests);
bool report_errors(Program *program);
