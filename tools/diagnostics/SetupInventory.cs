// SPDX-License-Identifier: GPL-3.0-only
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

namespace OpenPeripheral.Diagnostics
{
    public sealed class DeviceMetadata
    {
        public string[] HardwareIds;
        public string[] CompatibleIds;
        public string Description;
        public string BusDescription;
    }

    public static class SetupInventory
    {
        private const uint Present = 2;
        private const uint AllClasses = 4;
        private const uint DeviceInterface = 16;
        private const int InsufficientBuffer = 122;
        private const int InvalidData = 13;
        private const int NotFound = 1168;
        private const int NoMoreItems = 259;

        [StructLayout(LayoutKind.Sequential)]
        private struct DeviceInfo
        {
            public uint Size;
            public Guid ClassGuid;
            public uint DevInst;
            public IntPtr Reserved;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct PropertyKey
        {
            public Guid Category;
            public uint Id;
        }

        [DllImport("setupapi.dll", EntryPoint = "SetupDiGetClassDevsW", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr GetUsbSet(IntPtr classGuid, string enumerator, IntPtr hwnd, uint flags);

        [DllImport("setupapi.dll", EntryPoint = "SetupDiGetClassDevsW", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr GetHidSet(ref Guid classGuid, string enumerator, IntPtr hwnd, uint flags);

        [DllImport("setupapi.dll", EntryPoint = "SetupDiEnumDeviceInfo", SetLastError = true)]
        private static extern bool EnumDeviceInfo(IntPtr set, uint index, ref DeviceInfo info);

        [DllImport("setupapi.dll", EntryPoint = "SetupDiDestroyDeviceInfoList")]
        private static extern bool DestroySet(IntPtr set);

        [DllImport("setupapi.dll", EntryPoint = "SetupDiGetDeviceRegistryPropertyW", SetLastError = true)]
        private static extern bool ReadRegistryProperty(IntPtr set, ref DeviceInfo info, uint key,
            out uint type, [Out] byte[] buffer, uint size, out uint required);

        [DllImport("setupapi.dll", EntryPoint = "SetupDiGetDevicePropertyW", SetLastError = true)]
        private static extern bool ReadDeviceProperty(IntPtr set, ref DeviceInfo info, ref PropertyKey key,
            out uint type, [Out] byte[] buffer, uint size, out uint required, uint flags);

        private delegate bool ReadProperty(byte[] buffer, uint size, out uint type, out uint required);

        private static string[] ReadStrings(ReadProperty read, uint expectedType)
        {
            uint type, required;
            if (!read(null, 0, out type, out required))
            {
                int error = Marshal.GetLastWin32Error();
                if (error == InvalidData || error == NotFound) return new string[0];
                if (error != InsufficientBuffer) throw new Win32Exception(error);
            }
            if (required == 0) return new string[0];
            if (required > 65536) throw new InvalidOperationException("PnP property exceeds inventory size limit.");
            byte[] bytes = new byte[required];
            if (!read(bytes, (uint)bytes.Length, out type, out required))
            {
                int error = Marshal.GetLastWin32Error();
                if (error == InvalidData || error == NotFound) return new string[0];
                throw new Win32Exception(error);
            }
            if (type != expectedType || required > bytes.Length || required % 2 != 0)
                return new string[0];

            return Encoding.Unicode.GetString(bytes, 0, (int)required)
                .Split(new[] { '\0' }, StringSplitOptions.RemoveEmptyEntries);
        }

        private static string[] RegistryStrings(IntPtr set, DeviceInfo info, uint key, uint type)
        {
            return ReadStrings(delegate(byte[] buffer, uint size, out uint actualType, out uint required) {
                return ReadRegistryProperty(set, ref info, key, out actualType, buffer, size, out required);
            }, type);
        }

        private static string First(string[] values)
        {
            return values.Length == 0 ? null : values[0];
        }

        private static string BusDescription(IntPtr set, DeviceInfo info)
        {
            var key = new PropertyKey {
                Category = new Guid("540b947e-8b40-45bc-a8a2-6a0b894cbda2"),
                Id = 4
            };
            return First(ReadStrings(delegate(byte[] buffer, uint size, out uint type, out uint required) {
                return ReadDeviceProperty(set, ref info, ref key, out type, buffer, size, out required, 0);
            }, 18)); // DEVPROP_TYPE_STRING
        }

        public static DeviceMetadata[] Enumerate(bool hid)
        {
            var hidGuid = new Guid("4d1e55b2-f16f-11cf-88cb-001111000030");
            IntPtr set = hid
                ? GetHidSet(ref hidGuid, null, IntPtr.Zero, Present | DeviceInterface)
                : GetUsbSet(IntPtr.Zero, "USB", IntPtr.Zero, Present | AllClasses);
            if (set == new IntPtr(-1)) throw new Win32Exception(Marshal.GetLastWin32Error());

            try
            {
                var devices = new List<DeviceMetadata>();
                for (uint index = 0; ; index++)
                {
                    var info = new DeviceInfo { Size = (uint)Marshal.SizeOf(typeof(DeviceInfo)) };
                    if (!EnumDeviceInfo(set, index, ref info))
                    {
                        int error = Marshal.GetLastWin32Error();
                        if (error == NoMoreItems) return devices.ToArray();
                        throw new Win32Exception(error);
                    }
                    devices.Add(new DeviceMetadata {
                        HardwareIds = RegistryStrings(set, info, 1, 7), // Hardware IDs, REG_MULTI_SZ
                        CompatibleIds = RegistryStrings(set, info, 2, 7),
                        Description = First(RegistryStrings(set, info, 0, 1)), // Driver description, REG_SZ
                        BusDescription = BusDescription(set, info)
                    });
                }
            }
            finally
            {
                DestroySet(set);
            }
        }
    }
}
