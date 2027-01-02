/* The named pipe of the local channel on Windows. Same rules as the Unix socket: byte mode, no remote clients, the
 * default security (only this user, the administrators and the system), 64 KiB buffers, and the first instance alone
 * for the first creation. Ported from the Windows part of channel.rs. */
#include <windows.h>

#ifndef SPI_GETCLIENTAREAANIMATION
#define SPI_GETCLIENTAREAANIMATION 0x1042
#endif

/* 1 when the user turned the animations of Windows off: Accessibility, Visual effects, Animation effects. */
int xt_system_calm(void) {
    BOOL animate = TRUE;
    return SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &animate, 0) && !animate ? 1 : 0;
}

/* The app is linked without a console, and the linker then looks for WinMain. It starts in main, like the CLI. */
#pragma comment(linker, "/ENTRY:mainCRTStartup")

/* The handle of one pipe instance, or 0 (*err is set). */
HANDLE xt_pipe_create(const wchar_t *name, int first, unsigned long *err) {
    DWORD mode = PIPE_ACCESS_DUPLEX | (first ? FILE_FLAG_FIRST_PIPE_INSTANCE : 0);
    DWORD kind = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    HANDLE pipe = CreateNamedPipeW(name, mode, kind, PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0, NULL);
    if (pipe == INVALID_HANDLE_VALUE) {
        *err = GetLastError();
        return NULL;
    }
    *err = 0;
    return pipe;
}

/* 1 when a client is connected to the instance (also when it connected before the call). */
int xt_pipe_connect(HANDLE pipe, unsigned long *err) {
    *err = 0;
    if (ConnectNamedPipe(pipe, NULL)) return 1;
    *err = GetLastError();
    return *err == ERROR_PIPE_CONNECTED ? 1 : 0;
}

/* Opens the client end; waits up to patience_ms while every instance is busy. 0 when it cannot (*err is set). */
HANDLE xt_pipe_open(const wchar_t *name, unsigned long patience_ms, unsigned long *err) {
    DWORD start = GetTickCount();
    for (;;) {
        HANDLE pipe = CreateFileW(name, GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
        if (pipe != INVALID_HANDLE_VALUE) {
            *err = 0;
            return pipe;
        }
        *err = GetLastError();
        if (*err == ERROR_PIPE_BUSY && GetTickCount() - start < patience_ms) {
            WaitNamedPipeW(name, 20);
            continue;
        }
        return NULL;
    }
}

/* 1 when an instance is free, or it exists but all are busy; 0 when no pipe has the name. */
int xt_pipe_is_live(const wchar_t *name, unsigned long *err) {
    *err = 0;
    if (WaitNamedPipeW(name, 1)) return 1;
    *err = GetLastError();
    return *err != ERROR_FILE_NOT_FOUND;
}

/* Reads up to cap bytes. 1 when bytes came (*got), 0 at the end of the pipe, -1 on an error (*err is set). */
int xt_pipe_read(HANDLE pipe, unsigned char *buf, unsigned long cap, unsigned long *got, unsigned long *err) {
    *err = 0;
    *got = 0;
    if (ReadFile(pipe, buf, cap, got, NULL)) return *got > 0 ? 1 : 0;
    *err = GetLastError();
    return *err == ERROR_BROKEN_PIPE ? 0 : -1;
}

/* Writes all bytes and flushes them. 1 when all went out, 0 otherwise (*err is set). */
int xt_pipe_write(HANDLE pipe, const unsigned char *buf, unsigned long len, unsigned long *err) {
    DWORD done = 0;
    *err = 0;
    while (done < len) {
        DWORD wrote = 0;
        if (!WriteFile(pipe, buf + done, len - done, &wrote, NULL)) {
            *err = GetLastError();
            return 0;
        }
        done += wrote;
    }
    return FlushFileBuffers(pipe) ? 1 : 0;
}

/* The server end is flushed before it closes: closing a pipe drops what the caller has not read yet. */
void xt_pipe_finish(HANDLE pipe) {
    FlushFileBuffers(pipe);
    CloseHandle(pipe);
}

void xt_pipe_close(HANDLE pipe) {
    CloseHandle(pipe);
}
