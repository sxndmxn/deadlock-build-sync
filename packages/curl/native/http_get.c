/* One HTTPS GET with libcurl for Blood. Each thread keeps its connections in one curl handle. */
#define _GNU_SOURCE
#include <curl/curl.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

enum { FAILURE_NONE = 0, FAILURE_TIMEOUT = 1, FAILURE_CONNECTION = 2, FAILURE_SIZE = 3, FAILURE_OTHER = 4 };

typedef struct {
    uint8_t *body;
    size_t length;
    size_t capacity;
    uint64_t limit;
    bool exceeded;
    char *retry_after;
    char error[CURL_ERROR_SIZE];
    int32_t failure;
    int32_t status;
} http_response;

static pthread_once_t global_once = PTHREAD_ONCE_INIT;
static pthread_key_t handle_key;

static void close_handle(void *handle) { curl_easy_cleanup(handle); }

static void initialize(void) {
    curl_global_init(CURL_GLOBAL_DEFAULT);
    pthread_key_create(&handle_key, close_handle);
}

static http_response *from_handle(uint64_t handle) { return (http_response *)(uintptr_t)handle; }

static size_t receive_body(char *data, size_t size, size_t count, void *context) {
    http_response *response = context;
    size_t length = size * count;
    if (length > response->limit - response->length) {
        response->exceeded = true;
        return CURL_WRITEFUNC_ERROR;
    }
    if (length > response->capacity - response->length) {
        size_t capacity = response->capacity == 0 ? 65536 : response->capacity;
        while (capacity - response->length < length) capacity *= 2;
        uint8_t *body = realloc(response->body, capacity);
        if (body == NULL) return CURL_WRITEFUNC_ERROR;
        response->body = body;
        response->capacity = capacity;
    }
    if (length != 0) memcpy(response->body + response->length, data, length);
    response->length += length;
    return length;
}

static size_t receive_header(char *data, size_t size, size_t count, void *context) {
    static const char name[] = "retry-after:";
    http_response *response = context;
    size_t length = size * count;
    size_t start = sizeof(name) - 1;
    if (length >= start && strncasecmp(data, name, start) == 0 && response->retry_after == NULL) {
        size_t end = length;
        while (start < end && (data[start] == ' ' || data[start] == '\t')) start++;
        while (end > start && (data[end - 1] == '\r' || data[end - 1] == '\n' || data[end - 1] == ' ' || data[end - 1] == '\t')) end--;
        response->retry_after = strndup(data + start, end - start);
    }
    return length;
}

/* The client repeats a request after FAILURE_TIMEOUT and FAILURE_CONNECTION only. */
static int32_t classify_failure(CURLcode code, long status, bool exceeded, bool interrupted) {
    if (exceeded) return FAILURE_SIZE;
    switch (code) {
    case CURLE_OK: return FAILURE_NONE;
    /* A time limit during the body is final. */
    case CURLE_OPERATION_TIMEDOUT: return status == 0 ? FAILURE_TIMEOUT : FAILURE_OTHER;
    /* Other handshake errors, such as an unsupported protocol, are permanent. */
    case CURLE_SSL_CONNECT_ERROR: return interrupted ? FAILURE_CONNECTION : FAILURE_OTHER;
    case CURLE_GOT_NOTHING:
    case CURLE_PARTIAL_FILE:
    case CURLE_RECV_ERROR:
    case CURLE_SEND_ERROR: return FAILURE_CONNECTION;
    default: return FAILURE_OTHER;
    }
}

/* The header text has one `Name: value` header in each line. */
uint64_t deadlock_http_get(const uint8_t *url, size_t url_length, const uint8_t *headers, size_t headers_length,
                           uint64_t timeout_ms, uint64_t limit) {
    pthread_once(&global_once, initialize);
    http_response *response = calloc(1, sizeof(http_response));
    if (response == NULL) abort();
    response->limit = limit;
    CURL *curl = pthread_getspecific(handle_key);
    if (curl == NULL) {
        curl = curl_easy_init();
        pthread_setspecific(handle_key, curl);
    } else {
        curl_easy_reset(curl);
    }
    char *address = strndup((const char *)url, url_length);
    char *lines = strndup((const char *)headers, headers_length);
    if (curl == NULL || address == NULL || lines == NULL) abort();
    struct curl_slist *list = NULL;
    char *position = NULL;
    for (char *line = strtok_r(lines, "\n", &position); line != NULL; line = strtok_r(NULL, "\n", &position)) {
        list = curl_slist_append(list, line);
    }
    bool valid = curl_easy_setopt(curl, CURLOPT_URL, address) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_PROTOCOLS_STR, "http,https") == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_FOLLOWLOCATION, 0L) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_HTTP_VERSION, (long)CURL_HTTP_VERSION_1_1) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_ACCEPT_ENCODING, "gzip") == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_HTTPHEADER, list) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_TIMEOUT_MS, (long)(timeout_ms == 0 ? 1 : timeout_ms)) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_NOSIGNAL, 1L) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_SSL_VERIFYPEER, 1L) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_SSL_VERIFYHOST, 2L) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_ERRORBUFFER, response->error) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_WRITEFUNCTION, receive_body) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_WRITEDATA, response) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_HEADERFUNCTION, receive_header) == CURLE_OK &&
                 curl_easy_setopt(curl, CURLOPT_HEADERDATA, response) == CURLE_OK;
    CURLcode code = valid ? curl_easy_perform(curl) : CURLE_BAD_FUNCTION_ARGUMENT;
    long status = 0;
    curl_easy_getinfo(curl, CURLINFO_RESPONSE_CODE, &status);
    response->status = (int32_t)status;
    /* OpenSSL names a connection that closes during the handshake only in the error text. */
    bool interrupted = strstr(response->error, "SSL_ERROR_SYSCALL") != NULL || strstr(response->error, "unexpected eof") != NULL ||
                       strstr(response->error, "reset by peer") != NULL;
    response->failure = classify_failure(code, status, response->exceeded, interrupted);
    if (code != CURLE_OK && response->error[0] == 0) {
        strncpy(response->error, curl_easy_strerror(code), CURL_ERROR_SIZE - 1);
    }
    curl_easy_reset(curl);
    curl_slist_free_all(list);
    free(lines);
    free(address);
    return (uint64_t)(uintptr_t)response;
}

int32_t deadlock_http_failure(uint64_t handle) { return from_handle(handle)->failure; }
int32_t deadlock_http_status(uint64_t handle) { return from_handle(handle)->status; }
uint64_t deadlock_http_body_length(uint64_t handle) { return from_handle(handle)->length; }

/* Returns the length of the error text or of the Retry-After header plus one. Zero means no text. */
static const char *select_text(uint64_t handle, int32_t kind) {
    http_response *response = from_handle(handle);
    return kind == 0 ? response->error : response->retry_after;
}

uint64_t deadlock_http_text_length(uint64_t handle, int32_t kind) {
    const char *text = select_text(handle, kind);
    return text == NULL ? 0 : strlen(text) + 1;
}

void deadlock_http_text_copy(uint64_t handle, int32_t kind, uint8_t *output, size_t length) {
    const char *text = select_text(handle, kind);
    if (text != NULL && length <= strlen(text)) memcpy(output, text, length);
}

void deadlock_http_body_copy(uint64_t handle, uint8_t *output, size_t length) {
    http_response *response = from_handle(handle);
    if (length == response->length && length != 0) memcpy(output, response->body, length);
}

void deadlock_http_free(uint64_t handle) {
    http_response *response = from_handle(handle);
    free(response->body);
    free(response->retry_after);
    free(response);
}
