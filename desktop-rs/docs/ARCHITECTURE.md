# Diseño previsto

CLI y UI comparten modelos y ajustes de np-core. El extractor usa HTTP bloqueante en un pool acotado. La UI recibe resultados por eventos. libmpv mantiene las superficies de vídeo en GPU y egui dibuja controles con glow.

## Compatibilidad Android

Referencia da0f329, app/schemas/org.schabi.newpipe.database.AppDatabase/9.json.
subscriptions.uid enlaza con feed_group.uid por feed_group_subscription_join.
playlist_stream_join une playlists y streams por uid en orden join_index.
stream_history.stream_id apunta a streams.uid y conserva access_date y repeat_count.
remote_playlists es independiente. Preservar las demás tablas y la identidad Room.
BackupFileLocator requiere newpipe.db en la raíz del ZIP. NewPipeDatabase consolida WAL antes de copiar. Validar en copia temporal antes de sustituir datos.
