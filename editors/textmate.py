"""A TextMate tokenizer, for `check_grammars.py` to read the VS Code grammars as VS Code does.

It follows `vscode-textmate` where the grammars of `vscode/syntaxes` reach: `match`, `begin` and
`end`, `name`, `contentName`, the three kinds of captures, and `include` of a repository rule, of
`$self` and of another grammar. At each place the earliest match wins, and of matches that start
together the first: a rule's `end` before its patterns. A line is read with its line end, as VS
Code reads it.

Python's `re` stands in for Oniguruma: the grammars keep to the part of the syntax the two read
alike, and a pattern `re` cannot compile fails the check.
"""

import json
import re
from pathlib import Path


class Rule:
    """One rule of a grammar, its patterns resolved through the registry on first use."""

    # What a rule may hold here: a key this reader does not follow fails, as `while` or
    # `applyEndPatternLast` would be read otherwise than VS Code reads them.
    KEYS = {
        "name", "contentName", "match", "begin", "end", "captures", "beginCaptures",
        "endCaptures", "patterns", "include", "comment",
    }

    def __init__(self, raw: dict, grammar: "Grammar"):
        assert set(raw) <= self.KEYS, f"{grammar.scope_name}: unread keys {set(raw) - self.KEYS}"
        self.raw = raw
        self.grammar = grammar
        self.name = raw.get("name")
        self.content_name = raw.get("contentName")
        self.match = re.compile(raw["match"]) if "match" in raw else None
        self.begin = re.compile(raw["begin"]) if "begin" in raw else None
        assert ("begin" in raw) == ("end" in raw), f"a begin without an end: {raw}"
        self.patterns = [grammar.rule(pattern) for pattern in raw.get("patterns", [])]

    def candidates(self) -> list["Rule"]:
        """The rules that can match where this one's patterns are tried, includes expanded."""
        found = []
        for rule in self.patterns:
            if "include" in rule.raw:
                found += rule.grammar.included(rule.raw["include"]).candidates_of_self()
            else:
                found += rule.candidates_of_self()
        return found

    def candidates_of_self(self) -> list["Rule"]:
        if self.match is not None or self.begin is not None:
            return [self]
        return self.candidates()

    def end_after(self, begun: re.Match) -> re.Pattern:
        """What ends the rule begun there: a `\\1` of `end` is what the group of `begin` took."""
        taken = lambda group: re.escape(begun.group(int(group[1])) or "")
        return re.compile(re.sub(r"\\(\d)", taken, self.raw["end"]))

    def captures(self, kind: str) -> dict:
        return self.raw.get(kind) or self.raw.get("captures", {})


class Grammar:
    KEYS = {"$schema", "name", "scopeName", "patterns", "repository"}

    def __init__(self, raw: dict, registry: "Registry"):
        assert set(raw) <= self.KEYS, f"unread grammar keys {set(raw) - self.KEYS}"
        self.registry = registry
        self.scope_name = raw["scopeName"]
        self.repository = {}
        self.raw_repository = raw.get("repository", {})
        self.root = Rule({"patterns": raw["patterns"]}, self)

    def rule(self, raw: dict) -> Rule:
        return Rule(raw, self)

    def included(self, target: str) -> Rule:
        if target == "$self":
            return self.root
        if target.startswith("#"):
            name = target[1:]
            if name not in self.repository:
                assert name in self.raw_repository, f"{self.scope_name}: no rule {target}"
                self.repository[name] = self.rule(self.raw_repository[name])
            return self.repository[name]
        return self.registry.grammar(target).root


class Registry:
    def __init__(self, paths: list[Path]):
        self.grammars = {}
        for path in paths:
            grammar = Grammar(json.loads(path.read_text()), self)
            self.grammars[grammar.scope_name] = grammar

    def grammar(self, scope_name: str) -> Grammar:
        return self.grammars[scope_name]

    def tokenize(self, scope_name: str, text: str) -> list[list[tuple[str, ...]]]:
        """Each line's characters, each as the stack of scopes it is in, outermost first."""
        # A frame: the rule whose patterns are tried, the scopes of what it encloses, and what
        # ends it.
        stack = [(self.grammar(scope_name).root, (scope_name,), None)]
        lines = []
        for line in text.split("\n"):
            line += "\n"
            scopes = [stack[-1][1]] * len(line)
            self.tokenize_from(line, 0, stack, scopes)
            lines.append(scopes[:-1])
        return lines

    def tokenize_from(self, line: str, pos: int, stack: list, scopes: list):
        """Gives each character of `line` from `pos` on its scopes, and leaves in `stack` what the
        next line is read under."""
        # Every turn takes a character or changes the stack, and a stack changes at a place at
        # most once in each direction before a character is taken.
        turns_at_pos = 0
        while pos < len(line):
            turns_at_pos += 1
            assert turns_at_pos < 64, f"no progress at {line!r}:{pos}"
            rule, inner, end = stack[-1]
            best = None
            if end is not None:
                found = end.search(line, pos)
                if found:
                    best = (found.start(), "end", found, rule)
            for candidate in rule.candidates():
                regex = candidate.match or candidate.begin
                found = regex.search(line, pos)
                if found and (best is None or found.start() < best[0]):
                    best = (found.start(), "rule", found, candidate)
            if best is None:
                break
            start, kind, found, matched = best
            for at in range(pos, start):
                scopes[at] = inner
            if kind == "end":
                outer = stack[-2][1] + scope(matched.name)
                self.paint(scopes, found, outer, matched, "endCaptures")
                stack.pop()
            elif matched.match is not None:
                own = inner + scope(matched.name)
                self.paint(scopes, found, own, matched, "captures")
            else:
                own = inner + scope(matched.name)
                self.paint(scopes, found, own, matched, "beginCaptures")
                ended_by = matched.end_after(found)
                stack.append((matched, own + scope(matched.content_name), ended_by))
            if found.end() > pos:
                pos = found.end()
                turns_at_pos = 0
        for at in range(pos, len(line)):
            scopes[at] = stack[-1][1]

    def paint(self, scopes: list, found: re.Match, outer: tuple, matched: Rule, kind: str):
        """A character in several captures is in each, the enclosing one outermost: an enclosing
        group's number is the lower. A capture with patterns is read by them alone, as a text that
        ends with it: what one leaves open ends there."""
        captures = matched.captures(kind)
        groups = sorted((int(group), capture) for group, capture in captures.items())
        for at in range(found.start(), found.end()):
            inside = (raw["name"] for group, raw in groups
                      if "name" in raw and found.start(group) <= at < found.end(group))
            scopes[at] = outer + tuple(inside)
        for group, raw in groups:
            start, end = found.span(group)
            if "patterns" not in raw or start == end:
                continue
            rule = matched.grammar.rule({"patterns": raw["patterns"]})
            within = [(rule, scopes[start], None)]
            part = scopes[:end]
            self.tokenize_from(found.string[:end], start, within, part)
            scopes[start:end] = part[start:end]


def scope(name: str | None) -> tuple:
    return (name,) if name else ()
