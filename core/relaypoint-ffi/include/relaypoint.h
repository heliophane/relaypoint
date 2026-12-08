#ifndef RELAYPOINT_H
#define RELAYPOINT_H

#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct RelaypointEngine RelaypointEngine;
typedef void (*RpWakeCallback)(void *user_data);

char *rp_version(void);
void rp_string_free(char *ptr);

RelaypointEngine *rp_engine_create(const char *config_json, RpWakeCallback wake_cb, void *user_data);
void rp_engine_destroy(RelaypointEngine *engine);

char *rp_engine_dispatch(RelaypointEngine *engine, const char *command_json);
char *rp_engine_drain_events(RelaypointEngine *engine, uint32_t max_events);
char *rp_engine_snapshot(RelaypointEngine *engine);
char *rp_engine_server_inspector(RelaypointEngine *engine, const char *server_id);
char *rp_engine_raw_log(RelaypointEngine *engine, const char *server_id, uint32_t limit);
char *rp_engine_search_history(RelaypointEngine *engine, const char *query_json);
char *rp_engine_load_buffer_history(RelaypointEngine *engine, const char *query_json);
char *rp_engine_remote_status(RelaypointEngine *engine);
char *rp_test_remote_connection(const char *remote_config_json);
char *rp_parse_irc_line(const char *raw_line);

#ifdef __cplusplus
}
#endif

#endif
