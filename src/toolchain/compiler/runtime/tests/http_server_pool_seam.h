// Tests wait for a worker to claim a connection before exercising shutdown.
size_t http_pool_serving(HttpServer *server) {
  pthread_mutex_lock(&server->mutex);
  HttpPool *pool = server->pool;
  size_t serving = 0;
  if (pool) {
    pthread_mutex_lock(&pool->mutex);
    for (int index = 0; index < pool->workers; index++) {
      serving += pool->serving[index] >= 0 ? 1U : 0U;
    }
    pthread_mutex_unlock(&pool->mutex);
  }
  pthread_mutex_unlock(&server->mutex);
  return serving;
}
