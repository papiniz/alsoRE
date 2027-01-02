#pragma once

#define ALSORE_DEVICE_NAME L"\\Device\\AlsoreMon"
#define ALSORE_LINK_NAME L"\\DosDevices\\AlsoreMon"
#define IOCTL_ALSORE_READ CTL_CODE(FILE_DEVICE_UNKNOWN, 0x800, METHOD_BUFFERED, FILE_READ_ACCESS)

enum {
    AM_PROCESS_START = 1,
    AM_PROCESS_EXIT = 2,
    AM_REMOTE_THREAD = 3,
    AM_IMAGE_LOAD = 4,
    AM_REGISTRY_SET = 5,
    AM_DROPPED = 6
};

typedef struct _AM_RECORD {
    ULONG Size;
    ULONG Kind;
    LONGLONG Time;
    ULONG Pid;
    ULONG Other;
    ULONG TextBytes;
    ULONG Reserved;
    WCHAR Text[1];
} AM_RECORD;
