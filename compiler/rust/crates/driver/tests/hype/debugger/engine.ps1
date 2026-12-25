# What the system's `dbgeng.dll`, the engine WinDbg is made of, answers to a script of its commands, one a line,
# over an executable that it starts.
param([string] $script, [string] $executable)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;

public static class Engine
{
    [ComImport, Guid("4bf58045-d654-4c40-b0af-683090f356dc")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IOutput
    {
        void Output(uint mask, [MarshalAs(UnmanagedType.LPStr)] string text);
    }

    class Console : IOutput
    {
        public void Output(uint mask, string text) { System.Console.Write(text); }
    }

    [DllImport("dbgeng.dll", PreserveSig = false)]
    static extern void DebugCreate(ref Guid of, out IntPtr client);

    // The functions of its interfaces that are called here, each with its place among all of one's.
    delegate int CreateProcess(IntPtr client, ulong server,
        [MarshalAs(UnmanagedType.LPStr)] string command, uint flags);
    delegate int EndSession(IntPtr client, uint flags);
    delegate int SetOutputCallbacks(IntPtr client, IOutput output);
    delegate int GetExecutionStatus(IntPtr control, out uint status);
    delegate int AddEngineOptions(IntPtr control, uint options);
    delegate int Execute(IntPtr control, uint output,
        [MarshalAs(UnmanagedType.LPStr)] string command, uint flags);
    delegate int WaitForEvent(IntPtr control, uint flags, uint milliseconds);

    const int CreateProcessAt = 13, EndSessionAt = 26, SetOutputCallbacksAt = 34;
    const int GetExecutionStatusAt = 49, AddEngineOptionsAt = 54, ExecuteAt = 66, WaitForEventAt = 93;

    const uint InitialBreak = 0x20, OnlyThisProcess = 2, Terminate = 1;
    const uint IsStopped = 6, HasNoProgram = 7;
    const uint WaitMilliseconds = 60000;

    static T Function<T>(IntPtr of, int at)
    {
        var function = Marshal.ReadIntPtr(Marshal.ReadIntPtr(of), at * IntPtr.Size);
        return (T)(object)Marshal.GetDelegateForFunctionPointer(function, typeof(T));
    }

    static void Check(int result)
    {
        if (result != 0) throw new COMException("the engine", result);
    }

    public static void Run(string script, string executable)
    {
        var ofClient = new Guid("27fe5639-8407-4f47-8364-ee118fb08ac8");
        var ofControl = new Guid("5182e668-105e-416e-ad92-24ef800424ba");
        IntPtr client, control;
        DebugCreate(ref ofClient, out client);
        Check(Marshal.QueryInterface(client, ref ofControl, out control));
        var wait = Function<WaitForEvent>(control, WaitForEventAt);
        var execute = Function<Execute>(control, ExecuteAt);
        var status = Function<GetExecutionStatus>(control, GetExecutionStatusAt);
        var output = new Console();
        Check(Function<SetOutputCallbacks>(client, SetOutputCallbacksAt)(client, output));
        Check(Function<AddEngineOptions>(control, AddEngineOptionsAt)(control, InitialBreak));
        Check(Function<CreateProcess>(client, CreateProcessAt)(client, 0, executable,
            OnlyThisProcess));
        Check(wait(control, 0, WaitMilliseconds));
        foreach (var command in File.ReadAllLines(script))
        {
            // One that fails says so in what it prints.
            execute(control, 0, command, 0);
            uint now;
            Check(status(control, out now));
            if (now != IsStopped && now != HasNoProgram)
                Check(wait(control, 0, WaitMilliseconds));
        }
        Function<EndSession>(client, EndSessionAt)(client, Terminate);
        GC.KeepAlive(output);
    }
}
'@
[Engine]::Run((Resolve-Path $script).Path, (Resolve-Path $executable).Path)
