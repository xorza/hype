# What the system's `dbghelp.dll`, by which WinDbg and Visual Studio read a PDB, finds of an
# executable: for each function named, a line with its name, as its address gives it back, and
# the source lines its code goes through. Where a function stands in the place of a call, the line is
# `function>file:line` for it and for each it is in, the innermost first, and then the call's.
param([string] $executable, [Parameter(ValueFromRemainingArguments)] [string[]] $functions)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;

public static class Lines
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Symbol
    {
        public uint SizeOfStruct, TypeIndex;
        public ulong Reserved0, Reserved1;
        public uint Index, Size;
        public ulong ModBase;
        public uint Flags;
        public ulong Value, Address;
        public uint Register, Scope, Tag, NameLen, MaxNameLen;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 1024)]
        public string Name;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Line
    {
        public uint SizeOfStruct;
        public IntPtr Key;
        public uint Number;
        public IntPtr FileName;
        public ulong Address;
    }

    const string Library = "dbghelp.dll";
    const uint LoadLines = 0x10, ExactSymbols = 0x400, FailCriticalErrors = 0x200;

    [DllImport(Library)]
    static extern uint SymSetOptions(uint options);
    [DllImport(Library, CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool SymInitializeW(IntPtr process, string path, bool invade);
    [DllImport(Library, CharSet = CharSet.Unicode, SetLastError = true)]
    static extern ulong SymLoadModuleExW(IntPtr process, IntPtr file, string image,
        string module, ulong start, uint size, IntPtr data, uint flags);
    [DllImport(Library, CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool SymFromNameW(IntPtr process, string name, ref Symbol symbol);
    [DllImport(Library, CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool SymFromAddrW(IntPtr process, ulong address, out ulong past,
        ref Symbol symbol);
    [DllImport(Library, CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool SymGetLineFromAddrW64(IntPtr process, ulong address, out uint past,
        ref Line line);

    [DllImport(Library)]
    static extern uint SymAddrIncludeInlineTrace(IntPtr process, ulong address);
    [DllImport(Library, SetLastError = true)]
    static extern bool SymQueryInlineTrace(IntPtr process, ulong start, uint startContext,
        ulong startReturn, ulong address, out uint context, out uint frame);
    [DllImport(Library, CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool SymFromInlineContextW(IntPtr process, ulong address, uint context,
        out ulong past, ref Symbol symbol);
    [DllImport(Library, CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool SymGetLineFromInlineContextW(IntPtr process, ulong address, uint context,
        ulong start, out uint past, ref Line line);

    static Symbol NewSymbol()
    {
        // The size of the structure in C, which has one character of the name.
        return new Symbol { SizeOfStruct = 88, MaxNameLen = 1023 };
    }

    static void Check(bool isDone, string what)
    {
        if (!isDone) throw new Win32Exception(Marshal.GetLastWin32Error(), what);
    }

    static Line NewLine()
    {
        return new Line { SizeOfStruct = (uint)Marshal.SizeOf(typeof(Line)) };
    }

    static string TextOf(Line line)
    {
        return Path.GetFileName(Marshal.PtrToStringUni(line.FileName)) + ":" + line.Number;
    }

    static string PlaceOf(IntPtr process, ulong address)
    {
        uint past;
        var line = NewLine();
        var count = SymAddrIncludeInlineTrace(process, address);
        if (count == 0)
        {
            Check(SymGetLineFromAddrW64(process, address, out past, ref line), "line");
            return TextOf(line);
        }
        uint context, frame;
        Check(SymQueryInlineTrace(process, address, 0, address, address, out context, out frame),
            "calls");
        var text = "";
        for (var nth = 0U; nth < count; nth++)
        {
            ulong pastSymbol;
            var symbol = NewSymbol();
            Check(SymFromInlineContextW(process, address, context + nth, out pastSymbol,
                ref symbol), "call");
            line = NewLine();
            Check(SymGetLineFromInlineContextW(process, address, context + nth, 0, out past,
                ref line), "line of a call");
            text += symbol.Name + ">" + TextOf(line) + ",";
        }
        line = NewLine();
        Check(SymGetLineFromInlineContextW(process, address, context + count, 0, out past,
            ref line), "line around");
        return text + TextOf(line);
    }

    public static List<string> Of(string executable, string[] functions)
    {
        var process = new IntPtr(1);
        SymSetOptions(LoadLines | ExactSymbols | FailCriticalErrors);
        Check(SymInitializeW(process, Path.GetDirectoryName(executable), false), "initialize");
        var start = SymLoadModuleExW(process, IntPtr.Zero, executable, null, 0, 0, IntPtr.Zero, 0);
        Check(start != 0, "load");
        var texts = new List<string>();
        foreach (var function in functions)
        {
            var symbol = NewSymbol();
            Check(SymFromNameW(process, function, ref symbol), function);
            ulong pastSymbol;
            var found = NewSymbol();
            Check(SymFromAddrW(process, symbol.Address + 1, out pastSymbol, ref found), "address");
            var text = found.Name;
            var last = "";
            for (var address = symbol.Address; address < symbol.Address + symbol.Size; address++)
            {
                var place = PlaceOf(process, address);
                if (place == last) continue;
                last = place;
                text += " " + place;
            }
            texts.Add(text);
        }
        return texts;
    }
}
'@
[Lines]::Of((Resolve-Path $executable).Path, $functions)
