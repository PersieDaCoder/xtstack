/* The Windows Credential Manager calls of the platform package: CredReadW, CredWriteW and CredDeleteW from advapi32.
 * The Blood side passes UTF-16 names and raw bytes; this file keeps the CREDENTIALW structures in C. Same target names,
 * type and persistence as keyring 3.6 (CRED_TYPE_GENERIC, CRED_PERSIST_ENTERPRISE). */
#include <windows.h>
#include <wincred.h>

/* 1 when a credential is found and its blob is copied to out (*len is its size), 0 when there is none (*err is
 * ERROR_NOT_FOUND), -2 when the blob is longer than cap (*len is its size), -1 on any other error (*err is set). */
int xt_cred_read(const wchar_t *target, unsigned long cred_type, unsigned char *out, unsigned long cap,
                 unsigned long *len, unsigned long *err) {
    PCREDENTIALW cred = NULL;
    *len = 0;
    *err = 0;
    if (!CredReadW(target, cred_type, 0, &cred)) {
        *err = GetLastError();
        return *err == ERROR_NOT_FOUND ? 0 : -1;
    }
    *len = cred->CredentialBlobSize;
    if (cred->CredentialBlobSize > cap) {
        CredFree(cred);
        return -2;
    }
    if (cred->CredentialBlobSize > 0) {
        for (unsigned long i = 0; i < cred->CredentialBlobSize; i++) out[i] = cred->CredentialBlob[i];
    }
    CredFree(cred);
    return 1;
}

/* 1 when the credential is written, 0 otherwise (*err is set). */
int xt_cred_write(const wchar_t *target, const wchar_t *user, const wchar_t *comment, unsigned long cred_type,
                  const unsigned char *blob, unsigned long blob_len, unsigned long persist, unsigned long *err) {
    CREDENTIALW cred;
    ZeroMemory(&cred, sizeof(cred));
    cred.Type = cred_type;
    cred.TargetName = (LPWSTR)target;
    cred.Comment = (LPWSTR)comment;
    cred.CredentialBlobSize = blob_len;
    cred.CredentialBlob = (LPBYTE)blob;
    cred.Persist = persist;
    cred.UserName = (LPWSTR)user;
    *err = 0;
    if (!CredWriteW(&cred, 0)) {
        *err = GetLastError();
        return 0;
    }
    return 1;
}

/* 1 when the credential is deleted or was not there, 0 otherwise (*err is set). */
int xt_cred_delete(const wchar_t *target, unsigned long cred_type, unsigned long *err) {
    *err = 0;
    if (!CredDeleteW(target, cred_type, 0)) {
        *err = GetLastError();
        return *err == ERROR_NOT_FOUND ? 1 : 0;
    }
    return 1;
}
