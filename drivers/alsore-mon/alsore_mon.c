#include <ntifs.h>
#include <wdmsec.h>
#include "alsore_mon.h"

#define POOL_TAG 'noMA'
#define MAX_QUEUED 16384
#define MAX_TEXT_CHARS 600
#define PENDING_SLOTS 128
#define HEADER_BYTES (sizeof(AM_RECORD) - sizeof(WCHAR))
#define MIN(a, b) ((a) < (b) ? (a) : (b))

typedef struct _NODE {
    LIST_ENTRY Link;
    AM_RECORD Record;
} NODE;

static KSPIN_LOCK g_Lock;
static LIST_ENTRY g_Queue;
static ULONG g_Count;
static ULONG g_Dropped;
static PDEVICE_OBJECT g_Device;
static LARGE_INTEGER g_RegCookie;
static HANDLE g_Pending[PENDING_SLOTS];
static BOOLEAN g_HaveLink, g_HaveProcess, g_HaveThread, g_HaveImage, g_HaveRegistry;

DRIVER_INITIALIZE DriverEntry;
DRIVER_UNLOAD Unload;
DRIVER_DISPATCH Dispatch;

static BOOLEAN ContainsNoCase(PCUNICODE_STRING text, PCWSTR needle)
{
    ULONG n = 0, i, j;
    ULONG chars = text->Length / sizeof(WCHAR);
    while (needle[n]) {
        n++;
    }
    if (n == 0 || chars < n) {
        return FALSE;
    }
    for (i = 0; i + n <= chars; i++) {
        for (j = 0; j < n; j++) {
            if (RtlUpcaseUnicodeChar(text->Buffer[i + j]) != RtlUpcaseUnicodeChar(needle[j])) {
                break;
            }
        }
        if (j == n) {
            return TRUE;
        }
    }
    return FALSE;
}

static VOID Emit(ULONG kind, ULONG pid, ULONG other, PCUNICODE_STRING first, PCUNICODE_STRING second)
{
    ULONG firstChars = (first && first->Buffer) ? first->Length / sizeof(WCHAR) : 0;
    ULONG secondChars = (second && second->Buffer) ? second->Length / sizeof(WCHAR) : 0;
    ULONG room = MIN(firstChars + (second ? 1 + secondChars : 0), MAX_TEXT_CHARS);
    ULONG at = 0, n;
    ULONG capacity = (ULONG)(FIELD_OFFSET(NODE, Record) + HEADER_BYTES + (room + 1) * sizeof(WCHAR));
    NODE *node = ExAllocatePool2(POOL_FLAG_NON_PAGED, capacity, POOL_TAG);
    KIRQL irql;
    BOOLEAN full;

    if (!node) {
        InterlockedIncrement((volatile LONG *)&g_Dropped);
        return;
    }
    n = MIN(firstChars, room);
    if (n) {
        RtlCopyMemory(node->Record.Text, first->Buffer, n * sizeof(WCHAR));
    }
    at = n;
    if (second && at < room) {
        node->Record.Text[at++] = L'|';
        n = MIN(secondChars, room - at);
        if (n) {
            RtlCopyMemory(node->Record.Text + at, second->Buffer, n * sizeof(WCHAR));
        }
        at += n;
    }
    node->Record.Kind = kind;
    node->Record.Pid = pid;
    node->Record.Other = other;
    node->Record.Reserved = 0;
    node->Record.TextBytes = at * sizeof(WCHAR);
    node->Record.Size = (ULONG)((HEADER_BYTES + node->Record.TextBytes + 7) & ~7u);
    KeQuerySystemTimePrecise((PLARGE_INTEGER)&node->Record.Time);

    KeAcquireSpinLock(&g_Lock, &irql);
    full = g_Count >= MAX_QUEUED;
    if (!full) {
        InsertTailList(&g_Queue, &node->Link);
        g_Count++;
    } else {
        g_Dropped++;
    }
    KeReleaseSpinLock(&g_Lock, irql);
    if (full) {
        ExFreePoolWithTag(node, POOL_TAG);
    }
}

static VOID MarkPending(HANDLE pid)
{
    KIRQL irql;
    ULONG i;
    KeAcquireSpinLock(&g_Lock, &irql);
    for (i = 0; i < PENDING_SLOTS; i++) {
        if (g_Pending[i] == NULL) {
            g_Pending[i] = pid;
            break;
        }
    }
    KeReleaseSpinLock(&g_Lock, irql);
}

static BOOLEAN TakePending(HANDLE pid)
{
    KIRQL irql;
    ULONG i;
    BOOLEAN found = FALSE;
    KeAcquireSpinLock(&g_Lock, &irql);
    for (i = 0; i < PENDING_SLOTS; i++) {
        if (g_Pending[i] == pid) {
            g_Pending[i] = NULL;
            found = TRUE;
            break;
        }
    }
    KeReleaseSpinLock(&g_Lock, irql);
    return found;
}

static VOID ProcessNotify(PEPROCESS process, HANDLE pid, PPS_CREATE_NOTIFY_INFO info)
{
    UNREFERENCED_PARAMETER(process);
    if (info) {
        MarkPending(pid);
        Emit(AM_PROCESS_START, HandleToULong(pid), HandleToULong(info->ParentProcessId), info->ImageFileName, info->CommandLine);
    } else {
        Emit(AM_PROCESS_EXIT, HandleToULong(pid), 0, NULL, NULL);
    }
}

static VOID ThreadNotify(HANDLE pid, HANDLE tid, BOOLEAN create)
{
    HANDLE current;
    UNREFERENCED_PARAMETER(tid);
    if (!create) {
        return;
    }
    current = PsGetCurrentProcessId();
    if (current == pid || pid == NULL || HandleToULong(pid) == 4 || HandleToULong(current) == 4) {
        return;
    }
    if (TakePending(pid)) {
        return;
    }
    Emit(AM_REMOTE_THREAD, HandleToULong(current), HandleToULong(pid), NULL, NULL);
}

static VOID ImageNotify(PUNICODE_STRING name, HANDLE pid, PIMAGE_INFO info)
{
    BOOLEAN kernel = info && info->SystemModeImage;
    if (!name || !name->Buffer) {
        return;
    }
    if (!kernel && ContainsNoCase(name, L"\\Windows\\") && !ContainsNoCase(name, L"\\Windows\\Temp\\")) {
        return;
    }
    Emit(AM_IMAGE_LOAD, HandleToULong(pid), kernel ? 1 : 0, name, NULL);
}

static BOOLEAN WatchedKey(PCUNICODE_STRING key)
{
    static PCWSTR const needles[] = {
        L"\\CurrentVersion\\Run", L"\\Services\\", L"Image File Execution Options", L"\\Winlogon",
        L"\\Policies\\", L"Windows Defender", L"\\Environment", L"\\Explorer\\Shell Folders", L"\\Session Manager"
    };
    ULONG i;
    for (i = 0; i < RTL_NUMBER_OF(needles); i++) {
        if (ContainsNoCase(key, needles[i])) {
            return TRUE;
        }
    }
    return FALSE;
}

static NTSTATUS RegistryCallback(PVOID context, PVOID arg1, PVOID arg2)
{
    PCUNICODE_STRING keyName = NULL;
    PREG_SET_VALUE_KEY_INFORMATION set;
    WCHAR line[320];
    UNICODE_STRING detail;
    ULONG used = 0, copy;
    UNREFERENCED_PARAMETER(context);

    if ((REG_NOTIFY_CLASS)(ULONG_PTR)arg1 != RegNtPreSetValueKey || arg2 == NULL) {
        return STATUS_SUCCESS;
    }
    set = (PREG_SET_VALUE_KEY_INFORMATION)arg2;
    if (!NT_SUCCESS(CmCallbackGetKeyObjectIDEx(&g_RegCookie, set->Object, NULL, &keyName, 0)) || keyName == NULL) {
        return STATUS_SUCCESS;
    }
    if (WatchedKey(keyName)) {
        if (set->ValueName && set->ValueName->Buffer) {
            copy = MIN(set->ValueName->Length / sizeof(WCHAR), 100);
            RtlCopyMemory(line, set->ValueName->Buffer, copy * sizeof(WCHAR));
            used = copy;
        }
        line[used++] = L'=';
        if ((set->Type == REG_SZ || set->Type == REG_EXPAND_SZ) && set->Data && set->DataSize >= sizeof(WCHAR)) {
            copy = MIN(set->DataSize / sizeof(WCHAR), RTL_NUMBER_OF(line) - used - 1);
            __try {
                if (ExGetPreviousMode() != KernelMode) {
                    ProbeForRead(set->Data, copy * sizeof(WCHAR), 1);
                }
                RtlCopyMemory(line + used, set->Data, copy * sizeof(WCHAR));
                used += copy;
            } __except (EXCEPTION_EXECUTE_HANDLER) {
            }
        }
        detail.Buffer = line;
        detail.Length = (USHORT)(used * sizeof(WCHAR));
        detail.MaximumLength = detail.Length;
        Emit(AM_REGISTRY_SET, HandleToULong(PsGetCurrentProcessId()), 0, keyName, &detail);
    }
    CmCallbackReleaseKeyObjectIDEx(keyName);
    return STATUS_SUCCESS;
}

static ULONG Drain(PUCHAR out, ULONG capacity)
{
    KIRQL irql;
    ULONG used = 0;
    KeAcquireSpinLock(&g_Lock, &irql);
    if (g_Dropped && capacity >= sizeof(AM_RECORD) + 8) {
        AM_RECORD *record = (AM_RECORD *)out;
        RtlZeroMemory(record, sizeof(AM_RECORD));
        record->Size = (ULONG)((HEADER_BYTES + 7) & ~7u);
        record->Kind = AM_DROPPED;
        record->Other = g_Dropped;
        KeQuerySystemTimePrecise((PLARGE_INTEGER)&record->Time);
        used = record->Size;
        g_Dropped = 0;
    }
    while (!IsListEmpty(&g_Queue)) {
        NODE *node = CONTAINING_RECORD(g_Queue.Flink, NODE, Link);
        if (used + node->Record.Size > capacity) {
            break;
        }
        RtlCopyMemory(out + used, &node->Record, node->Record.Size);
        used += node->Record.Size;
        RemoveHeadList(&g_Queue);
        g_Count--;
        ExFreePoolWithTag(node, POOL_TAG);
    }
    KeReleaseSpinLock(&g_Lock, irql);
    return used;
}

NTSTATUS Dispatch(PDEVICE_OBJECT device, PIRP irp)
{
    PIO_STACK_LOCATION stack = IoGetCurrentIrpStackLocation(irp);
    NTSTATUS status = STATUS_SUCCESS;
    ULONG_PTR info = 0;
    UNREFERENCED_PARAMETER(device);

    if (stack->MajorFunction == IRP_MJ_DEVICE_CONTROL) {
        if (stack->Parameters.DeviceIoControl.IoControlCode == IOCTL_ALSORE_READ) {
            info = Drain((PUCHAR)irp->AssociatedIrp.SystemBuffer, stack->Parameters.DeviceIoControl.OutputBufferLength);
        } else {
            status = STATUS_INVALID_DEVICE_REQUEST;
        }
    }
    irp->IoStatus.Status = status;
    irp->IoStatus.Information = info;
    IoCompleteRequest(irp, IO_NO_INCREMENT);
    return status;
}

static VOID Teardown(VOID)
{
    if (g_HaveRegistry) {
        CmUnRegisterCallback(g_RegCookie);
        g_HaveRegistry = FALSE;
    }
    if (g_HaveImage) {
        PsRemoveLoadImageNotifyRoutine(ImageNotify);
        g_HaveImage = FALSE;
    }
    if (g_HaveThread) {
        PsRemoveCreateThreadNotifyRoutine(ThreadNotify);
        g_HaveThread = FALSE;
    }
    if (g_HaveProcess) {
        PsSetCreateProcessNotifyRoutineEx(ProcessNotify, TRUE);
        g_HaveProcess = FALSE;
    }
    if (g_HaveLink) {
        UNICODE_STRING link;
        RtlInitUnicodeString(&link, ALSORE_LINK_NAME);
        IoDeleteSymbolicLink(&link);
        g_HaveLink = FALSE;
    }
    if (g_Device) {
        IoDeleteDevice(g_Device);
        g_Device = NULL;
    }
    while (!IsListEmpty(&g_Queue)) {
        NODE *node = CONTAINING_RECORD(RemoveHeadList(&g_Queue), NODE, Link);
        ExFreePoolWithTag(node, POOL_TAG);
    }
    g_Count = 0;
}

VOID Unload(PDRIVER_OBJECT driver)
{
    UNREFERENCED_PARAMETER(driver);
    Teardown();
}

NTSTATUS DriverEntry(PDRIVER_OBJECT driver, PUNICODE_STRING registry)
{
    UNICODE_STRING name, link, sddl, altitude;
    NTSTATUS status;
    UNREFERENCED_PARAMETER(registry);

    KeInitializeSpinLock(&g_Lock);
    InitializeListHead(&g_Queue);
    RtlInitUnicodeString(&name, ALSORE_DEVICE_NAME);
    RtlInitUnicodeString(&link, ALSORE_LINK_NAME);
    RtlInitUnicodeString(&sddl, L"D:P(A;;GA;;;SY)(A;;GA;;;BA)");
    RtlInitUnicodeString(&altitude, L"385201");

    status = IoCreateDeviceSecure(driver, 0, &name, FILE_DEVICE_UNKNOWN, FILE_DEVICE_SECURE_OPEN, FALSE, &sddl, NULL, &g_Device);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    status = IoCreateSymbolicLink(&link, &name);
    if (!NT_SUCCESS(status)) {
        Teardown();
        return status;
    }
    g_HaveLink = TRUE;
    driver->MajorFunction[IRP_MJ_CREATE] = Dispatch;
    driver->MajorFunction[IRP_MJ_CLOSE] = Dispatch;
    driver->MajorFunction[IRP_MJ_DEVICE_CONTROL] = Dispatch;
    driver->DriverUnload = Unload;

    status = PsSetCreateProcessNotifyRoutineEx(ProcessNotify, FALSE);
    if (NT_SUCCESS(status)) {
        g_HaveProcess = TRUE;
        status = PsSetCreateThreadNotifyRoutine(ThreadNotify);
    }
    if (NT_SUCCESS(status)) {
        g_HaveThread = TRUE;
        status = PsSetLoadImageNotifyRoutine(ImageNotify);
    }
    if (NT_SUCCESS(status)) {
        g_HaveImage = TRUE;
        status = CmRegisterCallbackEx(RegistryCallback, &altitude, driver, NULL, &g_RegCookie, NULL);
    }
    if (!NT_SUCCESS(status)) {
        Teardown();
        return status;
    }
    g_HaveRegistry = TRUE;
    return STATUS_SUCCESS;
}
