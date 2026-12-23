/* A small DuckDB interface for Blood. Blood passes each session as an integer handle.
   Each session has one connection, one statement, and the current row of its result. */
#include "duckdb.h"

#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

/* This symbol selects the archive member that registers the JSON and Parquet extensions. */
extern int duckdb_rs_static_extension_autoregister;

typedef struct {
    duckdb_database database;
    atomic_uint users;
} shared_database;

typedef struct {
    shared_database *shared;
    duckdb_connection connection;
    duckdb_prepared_statement statement;
    duckdb_result result;
    bool has_result;
    duckdb_data_chunk chunk;
    idx_t chunk_rows;
    idx_t row;
    char *error;
    const char *text;
    idx_t text_length;
    uint64_t unsigned_value;
    int64_t signed_value;
    double float_value;
    const uint64_t *list;
} session;

enum { CELL_OK = 0, CELL_NULL = 1, CELL_TYPE = 2 };

static session *from_handle(uint64_t handle) { return (session *)(uintptr_t)handle; }

static char *copy_text(const char *text, size_t length) {
    char *copy = malloc(length + 1);
    if (copy == NULL) abort();
    if (length != 0) memcpy(copy, text, length);
    copy[length] = 0;
    return copy;
}

static int32_t set_error(session *self, const char *message) {
    free(self->error);
    if (message == NULL) message = "Unknown DuckDB error";
    self->error = copy_text(message, strlen(message));
    return -1;
}

static void clear_result(session *self) {
    if (self->chunk != NULL) duckdb_destroy_data_chunk(&self->chunk);
    self->chunk = NULL;
    self->chunk_rows = 0;
    self->row = 0;
    if (self->has_result) duckdb_destroy_result(&self->result);
    self->has_result = false;
}

static void clear_statement(session *self) {
    clear_result(self);
    if (self->statement != NULL) duckdb_destroy_prepare(&self->statement);
    self->statement = NULL;
}

static bool set_option(session *self, duckdb_config config, const char *name, const uint8_t *value, size_t length) {
    char *text = copy_text((const char *)value, length);
    duckdb_state state = duckdb_set_config(config, name, text);
    free(text);
    if (state == DuckDBSuccess) return true;
    set_error(self, "Invalid DuckDB configuration option");
    return false;
}

/* Opens a database. The session has an error when `duckdb_session_ready` returns zero. */
uint64_t duckdb_session_open(const uint8_t *path, size_t path_length, const uint8_t *threads, size_t threads_length,
                             const uint8_t *memory, size_t memory_length, const uint8_t *temporary,
                             size_t temporary_length, int32_t read_only) {
    session *self = calloc(1, sizeof(session));
    if (self == NULL || duckdb_rs_static_extension_autoregister == 0) abort();
    duckdb_config config = NULL;
    if (duckdb_create_config(&config) != DuckDBSuccess) {
        set_error(self, "Cannot create the DuckDB configuration");
        return (uint64_t)(uintptr_t)self;
    }
    bool valid = set_option(self, config, "threads", threads, threads_length) &&
                 set_option(self, config, "max_memory", memory, memory_length) &&
                 set_option(self, config, "duckdb_api", (const uint8_t *)"blood", 5);
    if (valid && read_only != 0) valid = set_option(self, config, "access_mode", (const uint8_t *)"READ_ONLY", 9);
    if (valid && temporary_length != 0) {
        valid = set_option(self, config, "temp_directory", temporary, temporary_length);
    }
    if (valid) {
        shared_database *shared = calloc(1, sizeof(shared_database));
        if (shared == NULL) abort();
        char *file = copy_text((const char *)path, path_length);
        char *message = NULL;
        if (duckdb_open_ext(file, &shared->database, config, &message) != DuckDBSuccess) {
            set_error(self, message);
            if (message != NULL) duckdb_free(message);
            duckdb_close(&shared->database);
            free(shared);
        } else {
            atomic_init(&shared->users, 1);
            self->shared = shared;
            if (duckdb_connect(shared->database, &self->connection) != DuckDBSuccess) {
                set_error(self, "Cannot connect to the DuckDB database");
            }
        }
        free(file);
    }
    duckdb_destroy_config(&config);
    return (uint64_t)(uintptr_t)self;
}

/* Opens one more connection to the same database. */
uint64_t duckdb_session_clone(uint64_t handle) {
    session *source = from_handle(handle);
    session *self = calloc(1, sizeof(session));
    if (self == NULL) abort();
    atomic_fetch_add(&source->shared->users, 1);
    self->shared = source->shared;
    if (duckdb_connect(self->shared->database, &self->connection) != DuckDBSuccess) {
        set_error(self, "Cannot connect to the DuckDB database");
    }
    return (uint64_t)(uintptr_t)self;
}

int32_t duckdb_session_ready(uint64_t handle) { return from_handle(handle)->error == NULL ? 1 : 0; }

void duckdb_session_close(uint64_t handle) {
    session *self = from_handle(handle);
    clear_statement(self);
    if (self->connection != NULL) duckdb_disconnect(&self->connection);
    if (self->shared != NULL && atomic_fetch_sub(&self->shared->users, 1) == 1) {
        duckdb_close(&self->shared->database);
        free(self->shared);
    }
    free(self->error);
    free(self);
}

uint64_t duckdb_session_error_length(uint64_t handle) {
    session *self = from_handle(handle);
    return self->error == NULL ? 0 : strlen(self->error);
}

void duckdb_session_error_copy(uint64_t handle, uint8_t *output, size_t length) {
    session *self = from_handle(handle);
    if (duckdb_session_error_length(handle) == length && length != 0) memcpy(output, self->error, length);
}

/* Runs all statements of the text without parameters. */
int32_t duckdb_session_run(uint64_t handle, const uint8_t *sql, size_t length) {
    session *self = from_handle(handle);
    clear_statement(self);
    char *text = copy_text((const char *)sql, length);
    duckdb_result result;
    memset(&result, 0, sizeof(result));
    duckdb_state state = duckdb_query(self->connection, text, &result);
    free(text);
    if (state != DuckDBSuccess) set_error(self, duckdb_result_error(&result));
    duckdb_destroy_result(&result);
    return state == DuckDBSuccess ? 0 : -1;
}

/* Prepares the last statement of the text and runs the statements before it. */
int32_t duckdb_session_prepare(uint64_t handle, const uint8_t *sql, size_t length) {
    session *self = from_handle(handle);
    clear_statement(self);
    char *text = copy_text((const char *)sql, length);
    duckdb_extracted_statements statements = NULL;
    idx_t count = duckdb_extract_statements(self->connection, text, &statements);
    int32_t status = 0;
    if (count == 0) {
        const char *message = duckdb_extract_statements_error(statements);
        status = set_error(self, message == NULL ? "The SQL text has no statement" : message);
    }
    for (idx_t index = 0; status == 0 && index < count; index++) {
        if (duckdb_prepare_extracted_statement(self->connection, statements, index, &self->statement) != DuckDBSuccess) {
            status = set_error(self, duckdb_prepare_error(self->statement));
        } else if (index + 1 < count) {
            duckdb_result result;
            memset(&result, 0, sizeof(result));
            if (duckdb_execute_prepared(self->statement, &result) != DuckDBSuccess) {
                status = set_error(self, duckdb_result_error(&result));
            }
            duckdb_destroy_result(&result);
            duckdb_destroy_prepare(&self->statement);
        }
    }
    duckdb_destroy_extracted(&statements);
    free(text);
    return status;
}

uint64_t duckdb_session_parameter_count(uint64_t handle) { return duckdb_nparams(from_handle(handle)->statement); }

/* Returns the position of a named parameter, or zero when the statement does not have it. */
uint64_t duckdb_session_parameter_index(uint64_t handle, const uint8_t *name, size_t length) {
    char *text = copy_text((const char *)name, length);
    idx_t index = 0;
    if (duckdb_bind_parameter_index(from_handle(handle)->statement, &index, text) != DuckDBSuccess) index = 0;
    free(text);
    return index;
}

static int32_t check_binding(session *self, duckdb_state state) {
    return state == DuckDBSuccess ? 0 : set_error(self, duckdb_prepare_error(self->statement));
}

int32_t duckdb_session_bind_text(uint64_t handle, uint64_t index, const uint8_t *value, size_t length) {
    session *self = from_handle(handle);
    const char *text = length == 0 ? "" : (const char *)value;
    return check_binding(self, duckdb_bind_varchar_length(self->statement, index, text, length));
}

int32_t duckdb_session_bind_unsigned(uint64_t handle, uint64_t index, uint64_t value) {
    session *self = from_handle(handle);
    return check_binding(self, duckdb_bind_uint64(self->statement, index, value));
}

int32_t duckdb_session_bind_signed(uint64_t handle, uint64_t index, int64_t value) {
    session *self = from_handle(handle);
    return check_binding(self, duckdb_bind_int64(self->statement, index, value));
}

int32_t duckdb_session_bind_boolean(uint64_t handle, uint64_t index, int32_t value) {
    session *self = from_handle(handle);
    return check_binding(self, duckdb_bind_boolean(self->statement, index, value != 0));
}

int32_t duckdb_session_bind_timestamp(uint64_t handle, uint64_t index, int64_t microseconds) {
    session *self = from_handle(handle);
    duckdb_timestamp value = {microseconds};
    return check_binding(self, duckdb_bind_timestamp(self->statement, index, value));
}

int32_t duckdb_session_execute(uint64_t handle) {
    session *self = from_handle(handle);
    clear_result(self);
    duckdb_state state = duckdb_execute_prepared(self->statement, &self->result);
    self->has_result = true;
    return state == DuckDBSuccess ? 0 : set_error(self, duckdb_result_error(&self->result));
}

/* Moves to the next row. Returns 1 for a row, 0 at the end, and -1 for an error. */
int32_t duckdb_session_next(uint64_t handle) {
    session *self = from_handle(handle);
    if (!self->has_result) return 0;
    if (self->chunk != NULL && self->row + 1 < self->chunk_rows) {
        self->row++;
        return 1;
    }
    do {
        if (self->chunk != NULL) duckdb_destroy_data_chunk(&self->chunk);
        self->chunk = duckdb_fetch_chunk(self->result);
        if (self->chunk == NULL) {
            const char *message = duckdb_result_error(&self->result);
            clear_result(self);
            return message == NULL || message[0] == 0 ? 0 : set_error(self, message);
        }
        self->chunk_rows = duckdb_data_chunk_get_size(self->chunk);
    } while (self->chunk_rows == 0);
    self->row = 0;
    return 1;
}

static void *cell_data(session *self, uint64_t column, duckdb_vector *vector, int32_t *status) {
    *status = CELL_TYPE;
    if (self->chunk == NULL || column >= duckdb_data_chunk_get_column_count(self->chunk)) return NULL;
    *vector = duckdb_data_chunk_get_vector(self->chunk, column);
    uint64_t *validity = duckdb_vector_get_validity(*vector);
    if (validity != NULL && !duckdb_validity_row_is_valid(validity, self->row)) {
        *status = CELL_NULL;
        return NULL;
    }
    *status = CELL_OK;
    return duckdb_vector_get_data(*vector);
}

/* Reads an integer or boolean cell. The value must fit the requested sign. */
static int32_t read_integer(session *self, uint64_t column, bool is_signed) {
    duckdb_vector vector;
    int32_t status;
    void *data = cell_data(self, column, &vector, &status);
    if (status != CELL_OK) return status;
    idx_t row = self->row;
    __int128 value;
    switch (duckdb_column_type(&self->result, column)) {
    case DUCKDB_TYPE_BOOLEAN: value = ((bool *)data)[row]; break;
    case DUCKDB_TYPE_TINYINT: value = ((int8_t *)data)[row]; break;
    case DUCKDB_TYPE_SMALLINT: value = ((int16_t *)data)[row]; break;
    case DUCKDB_TYPE_INTEGER: value = ((int32_t *)data)[row]; break;
    case DUCKDB_TYPE_BIGINT: value = ((int64_t *)data)[row]; break;
    case DUCKDB_TYPE_UTINYINT: value = ((uint8_t *)data)[row]; break;
    case DUCKDB_TYPE_USMALLINT: value = ((uint16_t *)data)[row]; break;
    case DUCKDB_TYPE_UINTEGER: value = ((uint32_t *)data)[row]; break;
    case DUCKDB_TYPE_UBIGINT: value = ((uint64_t *)data)[row]; break;
    case DUCKDB_TYPE_HUGEINT: {
        duckdb_hugeint huge = ((duckdb_hugeint *)data)[row];
        value = (__int128)(((unsigned __int128)(uint64_t)huge.upper << 64) | huge.lower);
        break;
    }
    default: return CELL_TYPE;
    }
    if (is_signed) {
        if (value < INT64_MIN || value > INT64_MAX) return CELL_TYPE;
        self->signed_value = (int64_t)value;
    } else {
        if (value < 0 || value > UINT64_MAX) return CELL_TYPE;
        self->unsigned_value = (uint64_t)value;
    }
    return CELL_OK;
}

int32_t duckdb_session_read_unsigned(uint64_t handle, uint64_t column) {
    return read_integer(from_handle(handle), column, false);
}

int32_t duckdb_session_read_signed(uint64_t handle, uint64_t column) {
    return read_integer(from_handle(handle), column, true);
}

int32_t duckdb_session_read_float(uint64_t handle, uint64_t column) {
    session *self = from_handle(handle);
    duckdb_vector vector;
    int32_t status;
    void *data = cell_data(self, column, &vector, &status);
    if (status != CELL_OK) return status;
    switch (duckdb_column_type(&self->result, column)) {
    case DUCKDB_TYPE_FLOAT: self->float_value = ((float *)data)[self->row]; return CELL_OK;
    case DUCKDB_TYPE_DOUBLE: self->float_value = ((double *)data)[self->row]; return CELL_OK;
    default: return CELL_TYPE;
    }
}

int32_t duckdb_session_read_text(uint64_t handle, uint64_t column) {
    session *self = from_handle(handle);
    duckdb_vector vector;
    int32_t status;
    void *data = cell_data(self, column, &vector, &status);
    if (status != CELL_OK) return status;
    if (duckdb_column_type(&self->result, column) != DUCKDB_TYPE_VARCHAR) return CELL_TYPE;
    duckdb_string_t *text = &((duckdb_string_t *)data)[self->row];
    self->text = duckdb_string_t_data(text);
    self->text_length = duckdb_string_t_length(*text);
    return CELL_OK;
}

/* Reads a list of unsigned 64-bit integers without null members. */
int32_t duckdb_session_read_list(uint64_t handle, uint64_t column) {
    session *self = from_handle(handle);
    duckdb_vector vector;
    int32_t status;
    void *data = cell_data(self, column, &vector, &status);
    if (status != CELL_OK) return status;
    if (duckdb_column_type(&self->result, column) != DUCKDB_TYPE_LIST) return CELL_TYPE;
    duckdb_vector child = duckdb_list_vector_get_child(vector);
    duckdb_logical_type type = duckdb_vector_get_column_type(child);
    duckdb_type identifier = duckdb_get_type_id(type);
    duckdb_destroy_logical_type(&type);
    if (identifier != DUCKDB_TYPE_UBIGINT) return CELL_TYPE;
    duckdb_list_entry entry = ((duckdb_list_entry *)data)[self->row];
    uint64_t *validity = duckdb_vector_get_validity(child);
    for (idx_t index = 0; validity != NULL && index < entry.length; index++) {
        if (!duckdb_validity_row_is_valid(validity, entry.offset + index)) return CELL_TYPE;
    }
    self->list = (const uint64_t *)duckdb_vector_get_data(child) + entry.offset;
    self->unsigned_value = entry.length;
    return CELL_OK;
}

uint64_t duckdb_session_unsigned(uint64_t handle) { return from_handle(handle)->unsigned_value; }
int64_t duckdb_session_signed(uint64_t handle) { return from_handle(handle)->signed_value; }
double duckdb_session_float(uint64_t handle) { return from_handle(handle)->float_value; }
uint64_t duckdb_session_text_length(uint64_t handle) { return from_handle(handle)->text_length; }

void duckdb_session_text_copy(uint64_t handle, uint8_t *output, size_t length) {
    session *self = from_handle(handle);
    if (length == self->text_length && length != 0) memcpy(output, self->text, length);
}

void duckdb_session_list_copy(uint64_t handle, uint64_t *output, size_t length) {
    session *self = from_handle(handle);
    if (length == self->unsigned_value && length != 0) memcpy(output, self->list, length * sizeof(uint64_t));
}
