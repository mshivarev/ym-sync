package dev.mshiv.ymsync

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

data class TrackInfo(
    val trackId: String,
    val title: String,
    val artist: String,
    val durationMs: Long,
    /** Kept so a track queued from this screen loses nothing on the way. */
    val albumId: String? = null,
    /** The album's name, when the core knows it. What the album view groups by. */
    val album: String? = null,
    /** Yandex's cover template, `avatars.yandex.net/…/%%`; see [coverUrl]. */
    val coverUri: String? = null,
    /** Who put it in the room's queue, as the relay stamped it. */
    val addedBy: String? = null,
) {
    /**
     * The cover at [size]×[size] pixels, or null when the core has none — a track
     * downloaded before covers were stored, or one that came from another peer.
     */
    fun coverUrl(size: Int): String? = coverUrlOf(coverUri, size)

    /** One of the listener's own imported files, not a Yandex track. */
    val isOwn: Boolean get() = trackId.startsWith("local_")

    /**
     * The shape `Native.queueTracks` takes: `ymsync_proto::TrackRef`.
     *
     * A row on screen already holds everything the room needs, so playing it costs
     * no lookup — see the note on `Session::queue_tracks`.
     */
    fun toJson(): JSONObject =
        JSONObject()
            .put("track_id", trackId)
            .put("title", title)
            .put("artist", artist)
            .put("duration_ms", durationMs)
            .apply {
                albumId?.let { put("album_id", it) }
                album?.let { put("album", it) }
                coverUri?.let { put("cover_uri", it) }
            }
}

/** Yandex's image CDN: the only place a cover is fetched from. */
private const val COVER_HOST = "avatars.yandex.net"

/**
 * A cover address from Yandex's template, at the size being drawn.
 *
 * Null when there is none — a track downloaded before covers were stored — and
 * also when the template points anywhere but Yandex's image CDN. The template
 * travels inside a track, and tracks reach this phone from whoever is in the
 * room, unchecked by the relay; without this a peer could make every phone in
 * the room fetch an address of its choosing.
 */
fun coverUrlOf(uri: String?, size: Int): String? {
    val template = uri?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    val path = template.removePrefix("https://").removePrefix("http://").removePrefix("//")
    if (!path.startsWith("$COVER_HOST/")) return null
    return "https://" + path.replace("%%", "${size}x$size")
}

/** What the search dropdown draws while somebody is typing. */
data class Suggest(
    /** Yandex's best guess: an artist, an album or a track. */
    val best: BestMatch?,
    /** Queries to offer as plain lines, in Yandex's own order. */
    val suggestions: List<String>,
) {
    val isEmpty: Boolean get() = best == null && suggestions.isEmpty()
}

data class BestMatch(
    /** `artist`, `album` or `track`. */
    val kind: String,
    val name: String,
    /** The artist under an album or a track; empty for an artist. */
    val subtitle: String,
    val coverUri: String?,
    /** What to search for when the row is pressed. */
    val query: String,
    /** Set when the guess is an album: pressing the row opens it instead. */
    val album: AlbumInfo? = null,
) {
    fun coverUrl(size: Int): String? = coverUrlOf(coverUri, size)

    /** What the row says under the name. */
    val kindLabel: String
        get() = when (kind) {
            "artist" -> "исполнитель"
            "album" -> "альбом"
            "track" -> "трек"
            else -> kind
        }
}

fun JSONObject.toSuggest(): Suggest =
    Suggest(
        best = optJSONObject("best")?.let { best ->
            BestMatch(
                kind = best.optString("kind"),
                name = best.optString("name"),
                subtitle = best.optString("subtitle"),
                coverUri = if (best.isNull("cover_uri")) null else best.optString("cover_uri"),
                query = best.optString("query"),
                album = best.optJSONObject("album")?.toAlbumInfo(),
            )
        },
        suggestions = optJSONArray("suggestions")
            ?.let { array -> (0 until array.length()).mapNotNull { array.optString(it).ifBlank { null } } }
            ?: emptyList(),
    )

/** An album as a search card or the head of the album screen shows it. */
data class AlbumInfo(
    val id: String,
    val title: String,
    val artist: String,
    val coverUri: String?,
    val year: Int?,
    val trackCount: Int?,
) {
    fun coverUrl(size: Int): String? = coverUrlOf(coverUri, size)
}

fun JSONObject.toAlbumInfo(): AlbumInfo =
    AlbumInfo(
        id = optString("id"),
        title = optString("title"),
        artist = optString("artist"),
        coverUri = if (isNull("cover_uri")) null else optString("cover_uri"),
        year = if (isNull("year")) null else optInt("year"),
        trackCount = if (isNull("track_count")) null else optInt("track_count"),
    )

/** The owner a playlist kept on this phone reports. */
const val LOCAL_OWNER = "local"

/** An artist's page head. */
data class ArtistInfo(
    val id: String,
    val name: String,
    val coverUri: String?,
    val monthlyListeners: Long?,
    val likes: Long?,
    val trackCount: Int?,
) {
    fun coverUrl(size: Int): String? = coverUrlOf(coverUri, size)
}

fun JSONObject.toArtistInfo(): ArtistInfo =
    ArtistInfo(
        id = optString("id"),
        name = optString("name"),
        coverUri = if (isNull("cover_uri")) null else optString("cover_uri"),
        monthlyListeners = if (isNull("monthly_listeners")) null else optLong("monthly_listeners"),
        likes = if (isNull("likes")) null else optLong("likes"),
        trackCount = if (isNull("track_count")) null else optInt("track_count"),
    )

/** One of the account's own playlists, as a card shows it. */
data class PlaylistInfo(
    val owner: String,
    val kind: String,
    val title: String,
    val trackCount: Int,
    val coverUri: String?,
) {
    fun coverUrl(size: Int): String? = coverUrlOf(coverUri, size)

    /** Kept on this phone rather than in the account. */
    val isLocal: Boolean get() = owner == LOCAL_OWNER
}

fun JSONObject.toPlaylistInfo(): PlaylistInfo =
    PlaylistInfo(
        owner = optString("owner"),
        kind = optString("kind"),
        title = optString("title"),
        trackCount = optInt("track_count"),
        coverUri = if (isNull("cover_uri")) null else optString("cover_uri"),
    )

/** A track's words; [lines] carries timings when [synced]. */
data class Lyrics(
    val synced: Boolean,
    val lines: List<LyricLine>,
    val text: String,
    val writers: List<String>,
)

data class LyricLine(val atMs: Long, val text: String)

fun JSONObject.toLyrics(): Lyrics =
    Lyrics(
        synced = optBoolean("synced"),
        lines = optJSONArray("lines")?.let { array ->
            (0 until array.length()).mapNotNull { index ->
                array.optJSONObject(index)?.let { LyricLine(it.optLong("at_ms"), it.optString("text")) }
            }
        } ?: emptyList(),
        text = optString("text"),
        writers = optJSONArray("writers")?.let { array ->
            (0 until array.length()).mapNotNull { array.optString(it).ifBlank { null } }
        } ?: emptyList(),
    )

/** One person in the room. */
data class Listener(val name: String, val you: Boolean)

/** A list of tracks as the core expects it. */
fun List<TrackInfo>.toJsonArray(): JSONArray =
    JSONArray().apply { this@toJsonArray.forEach { put(it.toJson()) } }

/** One downloaded track, as the offline screen lists it. */
data class CachedTrack(
    val track: TrackInfo,
    val bytes: Long,
    /** Downloaded on purpose rather than picked up while playing. */
    val pinned: Boolean,
)

/** Everything on this device's disk, plus how much room it takes. */
data class Library(
    val tracks: List<CachedTrack>,
    val bytes: Long,
    /** 0 means no limit. */
    val limitBytes: Long,
    val directory: String,
)

/**
 * This account's «Мне нравится», as the core last read it.
 *
 * Stored on disk, so it is on screen with no internet — and the ids in it are
 * what every heart on every list is drawn from.
 */
data class Likes(
    val tracks: List<TrackInfo>,
    /** When Yandex was last asked, in Unix ms. 0 means never. */
    val updatedMs: Long,
) {
    val ids: Set<String> = tracks.map { it.trackId }.toSet()
}

/** A room somebody on this network is holding. */
data class FoundRoom(
    /** Ready to put in the relay field: `ws://<address>:<port>`. */
    val relay: String,
    val room: String,
    val listeners: Int,
    /** False when that relay speaks another protocol version and would refuse us. */
    val compatible: Boolean,
)

/** Mirrors `ymsync::engine::Snapshot`. */
data class Snapshot(
    val connected: Boolean,
    val peers: Int,
    val queue: List<TrackInfo>,
    val index: Int,
    val track: TrackInfo?,
    val positionMs: Long,
    val durationMs: Long,
    val playing: Boolean,
    val loading: Boolean,
    /** The station feeding the room, if any. */
    val station: String?,
    /** Whether this device is the one feeding that station. */
    val feeding: Boolean,
    val driftMs: Long?,
    val rttMs: Long?,
    val notice: String?,
    /** Ids on this device's disk. */
    val cached: Set<String>,
    /** Bumped whenever [cached] changes. */
    val cacheRevision: Long,
    val cacheBytes: Long,
    /** Whether the track playing right now is in «Мне нравится». */
    val trackLiked: Boolean,
    /** Bumped whenever «Мне нравится» changes, here or on Yandex. */
    val likedRevision: Long,
    /** Ids the room can supply over the local network, whoever holds them. */
    val onLan: Set<String>,
    /** How many peers are offering their downloads. */
    val sharingPeers: Int,
    /** The track being downloaded for offline use, if any. */
    val downloading: String?,
    /** How many more are waiting behind it. */
    val downloadQueue: Int,
    /** Set when this device runs the room's relay: the address to give others. */
    val hosting: String?,
    /** `off`, `all` or `one` — the room's setting. */
    val repeat: String = "off",
    /** Whether the room's upcoming tracks are shuffled. */
    val shuffle: Boolean = false,
    /** Everybody in the room, this phone included. */
    val listeners: List<Listener> = emptyList(),
    /** The room holds the track at its start until every device has it loaded. */
    val waiting: Boolean = false,
    /** Bumped whenever a track is added to this phone's history. */
    val historyRevision: Long = 0,
)

/** Either the `ok` payload or the `error` text from a native call. */
sealed interface NativeResult {
    data class Ok(val value: JSONObject) : NativeResult
    data class Failed(val message: String) : NativeResult
}

fun parseReply(text: String): NativeResult =
    try {
        val root = JSONObject(text)
        when {
            root.has("error") -> NativeResult.Failed(root.getString("error"))
            // Calls that only acknowledge answer with a null payload.
            root.isNull("ok") -> NativeResult.Ok(JSONObject())
            else -> NativeResult.Ok(root.optJSONObject("ok") ?: JSONObject())
        }
    } catch (error: Exception) {
        NativeResult.Failed("не разобрать ответ ядра: ${error.message}")
    }

fun JSONObject.toTrackInfo() =
    TrackInfo(
        trackId = optString("track_id"),
        title = optString("title"),
        artist = optString("artist"),
        durationMs = optLong("duration_ms"),
        albumId = if (isNull("album_id")) null else optString("album_id"),
        album = if (isNull("album")) null else optString("album"),
        coverUri = if (isNull("cover_uri")) null else optString("cover_uri"),
        addedBy = if (isNull("added_by")) null else optString("added_by").ifBlank { null },
    )

/** One play in this phone's history. */
data class Played(val track: TrackInfo, val atMs: Long)

fun JSONArray.toTrackList(): List<TrackInfo> =
    (0 until length()).mapNotNull { optJSONObject(it)?.toTrackInfo() }

fun JSONArray.toIdSet(): Set<String> =
    (0 until length()).mapNotNull { optString(it).ifBlank { null } }.toSet()

fun JSONObject.toCachedTrack() =
    CachedTrack(track = toTrackInfo(), bytes = optLong("bytes"), pinned = optBoolean("pinned"))

fun JSONObject.toLibrary() =
    Library(
        tracks = optJSONArray("tracks")
            ?.let { array -> (0 until array.length()).mapNotNull { array.optJSONObject(it)?.toCachedTrack() } }
            ?: emptyList(),
        bytes = optLong("bytes"),
        limitBytes = optLong("limit_bytes"),
        directory = optString("directory"),
    )

fun JSONObject.toLikes() =
    Likes(
        tracks = optJSONArray("tracks")?.toTrackList() ?: emptyList(),
        updatedMs = optLong("updated_ms"),
    )

fun JSONObject.toFoundRoom() =
    FoundRoom(
        relay = optString("relay"),
        room = optString("room"),
        listeners = optInt("listeners"),
        compatible = optBoolean("compatible"),
    )

fun JSONArray.toFoundRooms(): List<FoundRoom> =
    (0 until length()).mapNotNull { optJSONObject(it)?.toFoundRoom() }

/**
 * Reads a snapshot from the core.
 *
 * The core leaves `queue` out when it has not changed — «Мне нравится» is over a
 * thousand tracks and would otherwise travel five times a second — so an absent
 * queue means "the same as before", not "empty". `cached` is trimmed the same way,
 * because a well-used offline library runs into the thousands of ids.
 */
fun JSONObject.toSnapshot(previous: Snapshot? = null) =
    Snapshot(
        connected = optBoolean("connected"),
        peers = optInt("peers"),
        queue = optJSONArray("queue")?.toTrackList() ?: previous?.queue ?: emptyList(),
        index = optInt("index"),
        track = optJSONObject("track")?.toTrackInfo(),
        positionMs = optLong("position_ms"),
        durationMs = optLong("duration_ms"),
        playing = optBoolean("playing"),
        loading = optBoolean("loading"),
        station = if (isNull("station")) null else optString("station"),
        feeding = optBoolean("feeding"),
        // `optLong` would turn a missing drift into a misleading zero.
        driftMs = if (isNull("drift_ms")) null else optLong("drift_ms"),
        rttMs = if (isNull("rtt_ms")) null else optLong("rtt_ms"),
        notice = if (isNull("notice")) null else optString("notice"),
        cached = optJSONArray("cached")?.toIdSet() ?: previous?.cached ?: emptySet(),
        cacheRevision = optLong("cache_revision"),
        cacheBytes = optLong("cache_bytes"),
        trackLiked = optBoolean("track_liked"),
        likedRevision = optLong("liked_revision"),
        onLan = optJSONArray("on_lan")?.toIdSet() ?: emptySet(),
        sharingPeers = optInt("sharing_peers"),
        downloading = if (isNull("downloading")) null else optString("downloading"),
        downloadQueue = optInt("download_queue"),
        hosting = if (isNull("hosting")) null else optString("hosting"),
        repeat = optString("repeat", "off"),
        waiting = optBoolean("waiting"),
        historyRevision = optLong("history_revision"),
        shuffle = optBoolean("shuffle"),
        listeners = optJSONArray("listeners")?.let { array ->
            (0 until array.length()).mapNotNull { index ->
                array.optJSONObject(index)?.let { Listener(it.optString("name"), it.optBoolean("you")) }
            }
        } ?: emptyList(),
    )

fun formatMs(ms: Long): String {
    val seconds = (ms.coerceAtLeast(0)) / 1000
    return "%d:%02d".format(seconds / 60, seconds % 60)
}

/** Binary units, to match what a file manager on the phone would report. */
fun formatSize(bytes: Long): String {
    val mib = bytes.coerceAtLeast(0) / (1024.0 * 1024.0)
    return if (mib >= 1024) "%.1f ГиБ".format(mib / 1024) else "%.1f МиБ".format(mib)
}

/**
 * Connection settings, kept in shared preferences. The field names in
 * [configJson] must match `ymsync::config::Config`, which rejects unknown keys.
 */
class Settings(context: Context) {
    private val prefs = context.getSharedPreferences("ymsync", Context.MODE_PRIVATE)

    /**
     * Where downloads live. Inside the app's own files directory, which is the one
     * place this process may write without asking for a permission — and it is
     * removed with the app, so nothing is left behind.
     */
    val cacheDir: String = context.filesDir.resolve("tracks").absolutePath

    var relay: String
        get() = prefs.getString(KEY_RELAY, "ws://10.0.2.2:8787")!!
        set(value) = prefs.edit().putString(KEY_RELAY, value).apply()

    var room: String
        get() = prefs.getString(KEY_ROOM, "home")!!
        set(value) = prefs.edit().putString(KEY_ROOM, value).apply()

    /** A ym-sync cloud server new rooms are made on; empty when there is none. */
    var cloudUrl: String
        get() = prefs.getString(KEY_CLOUD_URL, "")!!
        set(value) = prefs.edit().putString(KEY_CLOUD_URL, value).apply()

    /** The room's password. Everyone in the room needs the same one. */
    var password: String
        get() = prefs.getString(KEY_ROOM_TOKEN, "")!!
        set(value) = prefs.edit().putString(KEY_ROOM_TOKEN, value).apply()

    var yandexToken: String
        get() = prefs.getString(KEY_YANDEX_TOKEN, "")!!
        set(value) = prefs.edit().putString(KEY_YANDEX_TOKEN, value).apply()

    /**
     * The volume slider's position on the 0.4.0 cubic curve, sent as
     * `volume_curve = "cubic"`; the core converts it to its current curve. A
     * value saved when it was the gain itself is converted once, so the update
     * does not play quieter.
     */
    var volume: Float
        get() {
            if (!prefs.getBoolean(KEY_VOLUME_CUBIC, false)) {
                val old = prefs.getFloat(KEY_VOLUME, 0.8f).coerceIn(0f, 1f)
                prefs.edit()
                    .putFloat(KEY_VOLUME, Math.cbrt(old.toDouble()).toFloat())
                    .putBoolean(KEY_VOLUME_CUBIC, true)
                    .apply()
            }
            return prefs.getFloat(KEY_VOLUME, 0.93f)
        }
        set(value) = prefs.edit().putFloat(KEY_VOLUME, value).putBoolean(KEY_VOLUME_CUBIC, true).apply()

    /** Keep every track that plays, not only the ones downloaded on purpose. */
    var autoCache: Boolean
        get() = prefs.getBoolean(KEY_AUTO_CACHE, false)
        set(value) = prefs.edit().putBoolean(KEY_AUTO_CACHE, value).apply()

    /** What the room calls this phone. Empty means the phone's model name. */
    var name: String
        get() = prefs.getString(KEY_NAME, "")!!
        set(value) = prefs.edit().putString(KEY_NAME, value.trim()).apply()

    /** The equaliser's five bands, in decibels. */
    var equalizer: List<Float>
        get() = prefs.getString(KEY_EQ, "")!!.split(',').mapNotNull { it.trim().toFloatOrNull() }
            .let { it + List((5 - it.size).coerceAtLeast(0)) { 0f } }.take(5)
        set(value) = prefs.edit().putString(KEY_EQ, value.joinToString(",")).apply()

    /** What the room will actually be told. */
    val displayName: String
        get() = name.ifBlank { android.os.Build.MODEL ?: "телефон" }

    /** Gigabytes. Smaller than the desktop default: this is a phone. */
    var cacheLimitGb: Float
        get() = prefs.getFloat(KEY_CACHE_LIMIT, 2f)
        set(value) = prefs.edit().putFloat(KEY_CACHE_LIMIT, value).apply()

    /**
     * Fills in what a room needs to come up by itself.
     *
     * Pressing «Моя волна» or «Скачанное» outside a room raises one on this phone,
     * and neither a name nor a password is something to stop and ask for at that
     * moment. The password is random rather than empty because the relay refuses
     * a room without one; it is on the room page for whoever wants to join.
     */
    fun prepareForSolo() {
        if (room.isBlank()) room = "home"
        if (password.isBlank()) password = newPassword()
    }


    /** What still has to be filled in before a session can start. */
    val missing: List<String>
        get() = buildList {
            if (yandexToken.isBlank()) add("токен Яндекса")
            if (password.isBlank()) add("пароль комнаты")
        }

    /**
     * The settings as the core reads them.
     *
     * `host` is which button was pressed: «Хостить» runs the room's relay on this
     * phone — which is also what listening with no internet looks like, since the
     * queue and the playhead need an authority — and «Подключиться» dials [relay].
     */
    fun configJson(host: Boolean): String =
        JSONObject()
            .put("relay", relay)
            .put("room", room)
            .put("room_token", password)
            .put("yandex_token", yandexToken)
            .put("volume", volume.toDouble())
            .put("volume_curve", "cubic")
            .put("name", displayName)
            .put("equalizer", JSONArray().apply { equalizer.forEach { put(it.toDouble()) } })
            .put(
                "cache",
                JSONObject()
                    .put("dir", cacheDir)
                    .put("limit_gb", cacheLimitGb.toDouble())
                    .put("auto", autoCache),
            )
            // `port` 0 lets the system pick: a phone has no firewall rule that
            // needs a fixed one.
            .put("share", JSONObject().put("enabled", true).put("port", 0))
            .put(
                "host",
                JSONObject()
                    .put("enabled", host)
                    .put("bind", "0.0.0.0")
                    .put("port", 8787),
            )
            .toString()

    companion object {
        const val KEY_RELAY = "relay"
        const val KEY_ROOM = "room"
        const val KEY_ROOM_TOKEN = "room_token"
        const val KEY_CLOUD_URL = "cloud_url"
        private const val ALPHABET = "abcdefghijkmnpqrstuvwxyz23456789"

        fun newPassword(): String = random(12)

        /** A new room's id in the cloud: a part of its link nobody could guess. */
        fun newRoomId(): String = random(10)

        private fun random(length: Int): String {
            val random = java.security.SecureRandom()
            return (1..length).map { ALPHABET[random.nextInt(ALPHABET.length)] }.joinToString("")
        }

        /**
         * The link to a room at a relay's or a cloud server's address — the name
         * written as the desktop's `encodeURIComponent` and the core's
         * `ymsync::link::encode_room` write it, so all three agree.
         */
        fun linkTo(base: String, room: String): String {
            val name = buildString {
                for (byte in room.toByteArray(Charsets.UTF_8)) {
                    val c = (byte.toInt() and 0xFF).toChar()
                    if (c.isLetterOrDigit() && c.code < 128 || c in "-_.!~*'()") append(c)
                    else append("%%%02X".format(byte.toInt() and 0xFF))
                }
            }
            return "${base.trim().trimEnd('/')}/r/$name"
        }
        const val KEY_YANDEX_TOKEN = "yandex_token"
        const val KEY_VOLUME = "volume"
        const val KEY_VOLUME_CUBIC = "volume_cubic"
        const val KEY_AUTO_CACHE = "auto_cache"
        const val KEY_CACHE_LIMIT = "cache_limit_gb"
        const val KEY_NAME = "name"
        const val KEY_EQ = "equalizer"
    }
}
