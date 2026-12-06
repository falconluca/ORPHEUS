using System.ComponentModel;
using System.Diagnostics;
using System.Net;
using System.Runtime.InteropServices;

namespace Orpheus.Launcher;

internal enum ServerStatus { Offline, Starting, Online, Conflict }

internal static class LocalPorts
{
    private static readonly HashSet<int> Required = [1119, 21119, 3724];
    private const uint InsufficientBuffer = 122;
    private const uint IPv4 = 2;
    private const int OwnerPidListeners = 3;
    private const uint Loopback = 0x0100007F;
    private const int RowBytes = 24;

    internal static ServerStatus Status(string expectedServer, int? launchingPid = null)
    {
        List<(int Port, int Pid, uint Address)> listeners = ReadListeners();
        if (listeners.Count == 0)
            return launchingPid.HasValue ? ServerStatus.Starting : ServerStatus.Offline;

        int pid = listeners[0].Pid;
        if (launchingPid.HasValue && pid != launchingPid.Value
            || listeners.Any(row => row.Pid != pid || row.Address != Loopback))
            return ServerStatus.Conflict;

        try
        {
            using Process owner = Process.GetProcessById(pid);
            if (!string.Equals(owner.MainModule?.FileName, expectedServer, StringComparison.OrdinalIgnoreCase))
                return ServerStatus.Conflict;
        }
        catch (ArgumentException)
        {
            return ServerStatus.Offline;
        }
        catch (Win32Exception)
        {
            return ServerStatus.Conflict;
        }
        catch (InvalidOperationException)
        {
            return ServerStatus.Offline;
        }

        return listeners.Select(row => row.Port).ToHashSet().SetEquals(Required)
            ? ServerStatus.Online : ServerStatus.Starting;
    }

    private static List<(int Port, int Pid, uint Address)> ReadListeners()
    {
        uint bytes = 0;
        uint result = GetExtendedTcpTable(IntPtr.Zero, ref bytes, false, IPv4, OwnerPidListeners, 0);
        if (result != InsufficientBuffer)
            throw new Win32Exception((int)result, "Could not inspect local server ports.");

        // Listeners can change between the size query and the actual read.
        for (int attempt = 0; attempt < 3; attempt++)
        {
            int capacity = checked((int)bytes);
            IntPtr table = Marshal.AllocHGlobal(capacity);
            try
            {
                result = GetExtendedTcpTable(table, ref bytes, false, IPv4, OwnerPidListeners, 0);
                if (result == InsufficientBuffer)
                    continue;
                if (result != 0)
                    break;
                int count = Marshal.ReadInt32(table);
                if (count < 0 || count > (capacity - sizeof(int)) / RowBytes)
                    break;
                List<(int, int, uint)> rows = [];
                for (int i = 0; i < count; i++)
                {
                    var row = IntPtr.Add(table, sizeof(int) + i * RowBytes);
                    uint address = unchecked((uint)Marshal.ReadInt32(row, 4));
                    int networkPort = Marshal.ReadInt32(row, 8);
                    int port = unchecked((ushort)IPAddress.NetworkToHostOrder((short)networkPort));
                    if ((address == Loopback || address == 0) && Required.Contains(port))
                        rows.Add((port, Marshal.ReadInt32(row, 20), address));
                }
                return rows;
            }
            finally
            {
                Marshal.FreeHGlobal(table);
            }
        }
        throw new Win32Exception((int)result, "Could not inspect local server ports.");
    }

    [DllImport("iphlpapi.dll", ExactSpelling = true)]
    private static extern uint GetExtendedTcpTable(
        IntPtr table, ref uint bytes, [MarshalAs(UnmanagedType.Bool)] bool sort,
        uint addressFamily, int tableClass, uint reserved);
}
