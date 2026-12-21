package dev.mshiv.ymsync

import android.Manifest
import android.content.Intent
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

private val Bg = Color(0xFF0B0B0D)
private val Surface1 = Color(0xFF16161A)
private val Surface2 = Color(0xFF1F1F25)
private val Surface3 = Color(0xFF2A2A31)
private val Accent = Color(0xFFFFD52E)
private val AccentInk = Color(0xFF1A1500)
private val Dim = Color(0xFF8E8E99)
private val Good = Color(0xFF4EC97A)
private val Warn = Color(0xFFFFC72C)
private val Bad = Color(0xFFFF5A5F)
/// Marks a listener's own imported file.
private val OwnFile = Color(0xFF8FB8FF)

private val LikesGradient = Brush.linearGradient(listOf(Color(0xFFFF5A6E), Color(0xFFB3122F)))
private val OfflineGradient = Brush.linearGradient(listOf(Color(0xFF3A7BFF), Color(0xFF2439A8)))
private val AlbumsGradient = Brush.linearGradient(listOf(Color(0xFFFFB800), Color(0xFFD9480F)))

/// How much has to be typed before the search runs by itself. Below this, only
/// the keyboard's search key searches: two letters match half the catalogue, and
/// every keystroke would be a wasted request.
private const val LIVE_SEARCH_FROM = 3

/// How long to wait after the last keystroke before asking. Long enough that
/// typing a word is one request rather than six, short enough not to feel slow.
private const val TYPING_PAUSE_MS = 180L


private class Invitation(val relay: String, val password: String)

private fun parseInvitation(link: String): Invitation? =
    when (val result = parseReply(Native.parseInvite(link))) {
        is NativeResult.Failed -> {
            SyncHolder.say(result.message)
            null
        }
        is NativeResult.Ok -> Invitation(result.value.getString("relay"), result.value.getString("password"))
    }

class MainActivity : ComponentActivity() {
    private var invitation by mutableStateOf<Invitation?>(null)

    private fun acceptIntent(intent: Intent) {
        if (intent.action != Intent.ACTION_VIEW || intent.scheme != "ymsync") return
        val link = intent.dataString ?: return
        setIntent(Intent(this, MainActivity::class.java))
        invitation = parseInvitation(link)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        acceptIntent(intent)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val settings = Settings(this)
        if (savedInstanceState == null) acceptIntent(intent)
        setContent {
            MaterialTheme(
                colorScheme = darkColorScheme(
                    primary = Accent,
                    onPrimary = AccentInk,
                    secondaryContainer = Surface3,
                    background = Bg,
                    surface = Bg,
                    surfaceVariant = Surface2,
                    surfaceContainer = Surface1,
                    onSurfaceVariant = Dim,
                    outline = Surface3,
                ),
            ) {
                Surface(modifier = Modifier.fillMaxSize(), color = Bg) {
                    App(settings, invitation) { invitation = null }
                }
            }
        }
    }
}

/// The four pages behind the bottom bar.
private enum class Screen(val label: String, val icon: ImageVector) {
    HOME("Главная", AppIcons.Note),
    QUEUE("Очередь", AppIcons.Queue),
    LIBRARY("Коллекция", AppIcons.Library),
    ROOM("Комната", AppIcons.Devices),
}

/// What every page needs to act on the room, gathered so the pages take one
/// argument instead of a dozen.
private class Room(
    val snapshot: Snapshot?,
    val running: Boolean,
    val likedIds: Set<String>,
    val scope: CoroutineScope,
    /// Runs something in a room, raising one on this phone first if there is none.
    val inRoom: (() -> Unit) -> Unit,
) {
    val canDrive: Boolean get() = running

    fun mark(trackId: String): Mark = markFor(snapshot, trackId)

    fun like(track: TrackInfo) {
        val liked = track.trackId in likedIds
        scope.launch { Commands.like(track, !liked)?.let { SyncHolder.say(it) } }
    }

    /// The row already holds the whole track, so nothing is asked of Yandex here
    /// — see `Commands.queueTracks`.
    fun enqueue(tracks: List<TrackInfo>, replace: Boolean = false) {
        inRoom {
            scope.launch {
                Commands.queueTracks(tracks, replace).onFailure { SyncHolder.say(it.message) }
            }
        }
    }

    /// Plays a list from the track that was pressed, as any music player does:
    /// the list becomes the queue, so «next» goes on through it and «previous»
    /// goes back. Adding without interrupting is the row's own queue button.
    fun playFrom(tracks: List<TrackInfo>, index: Int) {
        if (tracks.isEmpty()) return
        inRoom {
            scope.launch {
                Commands.queueTracks(tracks, replace = true, start = index)
                    .onFailure { SyncHolder.say(it.message) }
            }
        }
    }

    /// Right after the track playing, for the whole room.
    fun playNext(tracks: List<TrackInfo>, what: String) {
        if (tracks.isEmpty()) return
        inRoom {
            scope.launch {
                val problem = Commands.playNext(tracks)
                SyncHolder.say(problem ?: "следующим: $what")
            }
        }
    }

    /// Off → the queue → one track → off. The room's setting, not this phone's.
    fun cycleRepeat() {
        val next = when (snapshot?.repeat) {
            "off", null -> "all"
            "all" -> "one"
            else -> "off"
        }
        scope.launch { Commands.send("repeat") { put("mode", next) }?.let { SyncHolder.say(it) } }
    }

    fun toggleShuffle() {
        val on = snapshot?.shuffle != true
        scope.launch { Commands.send("shuffle") { put("on", on) }?.let { SyncHolder.say(it) } }
    }

    /// One track onto the end of the queue, without touching what plays.
    fun addToQueue(track: TrackInfo) {
        inRoom {
            scope.launch {
                Commands.queueTracks(listOf(track))
                    .onSuccess { SyncHolder.say("в очереди: ${track.artist} — ${track.title}") }
                    .onFailure { SyncHolder.say(it.message) }
            }
        }
    }

    fun send(action: String) {
        scope.launch { Commands.send(action)?.let { SyncHolder.say(it) } }
    }

    fun load(kind: String, value: String, replace: Boolean) {
        inRoom {
            scope.launch {
                Commands.queueFrom(kind, value, replace)
                    .onSuccess { count ->
                        SyncHolder.say(
                            when {
                                kind == "wave" && replace -> "волна включена"
                                kind == "wave" -> "волна продолжит очередь"
                                replace -> "играю: ${tracksWord(count)}"
                                else -> "добавлено в очередь: ${tracksWord(count)}"
                            },
                        )
                    }
                    .onFailure { SyncHolder.say(it.message) }
            }
        }
    }
}

@Composable
private fun App(settings: Settings, invitation: Invitation?, consumed: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    val snapshot by SyncHolder.snapshot.collectAsStateWithLifecycle()
    val running by SyncHolder.running.collectAsStateWithLifecycle()
    val message by SyncHolder.message.collectAsStateWithLifecycle()

    var screen by rememberSaveable { mutableStateOf(if (running) Screen.HOME else Screen.ROOM) }
    var playerOpen by rememberSaveable { mutableStateOf(false) }
    // An album opened from search: its page, until back or a menu tab.
    var openAlbum by remember { mutableStateOf<AlbumInfo?>(null) }
    // One of the account's playlists, opened from the collection.
    var openPlaylist by remember { mutableStateOf<PlaylistInfo?>(null) }
    // The artist of a track, opened from the player.
    var openArtist by remember { mutableStateOf<TrackInfo?>(null) }
    // Tracks like one, opened from the player.
    var openSimilar by remember { mutableStateOf<TrackInfo?>(null) }
    // The lyrics, over everything like the full player.
    var lyricsOpen by rememberSaveable { mutableStateOf(false) }
    // Yandex's sign-in page, over everything.
    var loginOpen by rememberSaveable { mutableStateOf(false) }
    // Lifted out of the collection page so the home tiles can open a given view
    // of it: «Мне нравится» is a tile there and a tab here.
    var libraryTab by rememberSaveable { mutableStateOf(LibraryTab.ALL) }
    var library by remember { mutableStateOf<Library?>(null) }
    var likes by remember { mutableStateOf<Likes?>(null) }

    fun join(invite: Invitation) {
        consumed()
        SyncService.join(context, settings, invite.relay, invite.password)
    }

    if (invitation != null) {
        val current = snapshot?.hosting ?: settings.relay
        val same = current.trimEnd('/').replaceFirst(Regex("^http"), "ws") == invitation.relay
        if (!running || same) {
            LaunchedEffect(invitation) {
                if (running) {
                    consumed()
                    SyncHolder.say("Вы уже в этой комнате")
                } else {
                    join(invitation)
                }
            }
        } else {
            AlertDialog(
                onDismissRequest = consumed,
                title = { Text("Перейти в другую комнату?") },
                text = {
                    Text(if (snapshot?.hosting != null)
                        "Вы держите комнату на телефоне. При переходе она закроется для всех участников."
                    else "Вы выйдете из текущей комнаты и войдёте по приглашению.")
                },
                confirmButton = { TextButton(onClick = { join(invitation) }) { Text("Перейти") } },
                dismissButton = { TextButton(onClick = consumed) { Text("Остаться") } },
            )
        }
    }

    // A newer release on GitHub, asked about once per launch. Null when there is
    // none or GitHub could not be reached — either way nothing is shown.
    var update by remember { mutableStateOf<Release?>(null) }
    LaunchedEffect(Unit) { update = Updater.latest(context) }

    // A finished download changes the disk, and the cache revision is how the
    // core says so — cheaper than re-reading the list on every snapshot.
    LaunchedEffect(running, snapshot?.cacheRevision) {
        library = if (running) Commands.library().getOrNull() else null
    }

    // The same idea for «Мне нравится»: the core re-reads it from Yandex on
    // connecting and bumps this whenever it changes, so the list itself never has
    // to travel in a snapshot — it runs to over a thousand tracks.
    LaunchedEffect(running, snapshot?.likedRevision) {
        likes = if (running) Commands.likes().getOrNull() else null
    }

    // Into the room means music: go where it starts. Out of it means the room page,
    // since nothing else works until you are back in.
    LaunchedEffect(running) {
        if (running && screen == Screen.ROOM) screen = Screen.HOME
        if (!running) {
            screen = Screen.ROOM
            playerOpen = false
        }
    }

    // The player lives in the shade as well as on screen, and a notification needs
    // permission from Android 13 on.
    val askNotifications = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { }
    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            askNotifications.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    // What was asked for before there was a room to ask it of. Held until the
    // room is up, then run in the order it was pressed — pressing «Моя волна»
    // outside a room should start the wave, not just a room with nothing playing
    // in it. A list rather than one slot: the search fires by itself after a pause
    // in typing, and a press that lands while the room is still coming up must
    // not wipe out the search, nor the other way round.
    var pending by remember { mutableStateOf<List<() -> Unit>>(emptyList()) }
    var raising by remember { mutableStateOf(false) }

    LaunchedEffect(running) {
        if (running) {
            raising = false
            val due = pending
            pending = emptyList()
            due.forEach { it() }
        }
    }

    // A room that never comes up — a busy port, a refused token — must not leave
    // presses waiting for it forever.
    LaunchedEffect(pending, running) {
        if (pending.isNotEmpty() && !running) {
            delay(30_000)
            if (!running) {
                pending = emptyList()
                raising = false
            }
        }
    }

    // A room comes up with whatever this phone has: a name and a password are
    // filled in when blank, and a Yandex token is not needed at all — without one
    // the room plays what is downloaded here and what the other devices offer.
    val inRoom: (() -> Unit) -> Unit = { action ->
        if (running) {
            action()
        } else {
            pending = pending + action
            if (!raising) {
                raising = true
                settings.prepareForSolo()
                SyncHolder.say("поднимаю комнату на этом телефоне…")
                SyncService.start(context, settings.configJson(host = true), true)
            }
        }
    }

    val room = Room(snapshot, running, likes?.ids ?: emptySet(), scope, inRoom)

    BackHandler(enabled = playerOpen && !lyricsOpen) { playerOpen = false }
    BackHandler(enabled = lyricsOpen) { lyricsOpen = false }
    BackHandler(enabled = loginOpen) { loginOpen = false }
    // An open album sits on top of the home page; back returns to it.
    BackHandler(enabled = openAlbum != null && !playerOpen) { openAlbum = null }
    BackHandler(enabled = openPlaylist != null && openAlbum == null && !playerOpen) { openPlaylist = null }
    BackHandler(enabled = openArtist != null && openAlbum == null && !playerOpen) { openArtist = null }
    BackHandler(enabled = openSimilar != null && openAlbum == null && !playerOpen) { openSimilar = null }

    Box(Modifier.fillMaxSize()) {
        Scaffold(
            containerColor = Bg,
            bottomBar = {
                Column(Modifier.background(Bg)) {
                    Toast(message)
                    if (running && snapshot?.track != null) {
                        MiniPlayer(room, onOpen = { playerOpen = true })
                    }
                    BottomNav(screen) {
                        screen = it
                        openAlbum = null
                        openPlaylist = null
                        openArtist = null
                        openSimilar = null
                    }
                }
            },
        ) { insets ->
            Box(
                Modifier
                    .fillMaxSize()
                    .padding(insets),
            ) {
                val album = openAlbum
                val playlist = openPlaylist
                val artistOf = openArtist
                val similarTo = openSimilar
                // An album opened from an artist's page sits on top of it.
                if (album != null) {
                    AlbumScreen(album, room, onBack = { openAlbum = null })
                } else if (similarTo != null) {
                    SimilarScreen(similarTo, room, onBack = { openSimilar = null })
                } else if (artistOf != null) {
                    ArtistScreen(artistOf, room, onBack = { openArtist = null }, onOpenAlbum = { openAlbum = it })
                } else if (playlist != null) {
                    PlaylistScreen(playlist, room, onBack = { openPlaylist = null })
                } else when (screen) {
                    Screen.HOME -> HomeScreen(
                        room = room,
                        library = library,
                        likes = likes,
                        update = update,
                        onRoom = { screen = Screen.ROOM },
                        onOpenAlbum = { openAlbum = it },
                        // A tile opens its view of the collection. Playing is the
                        // round button there, not the tile: the tile is a way in
                        // to the list, the way a playlist card is anywhere else.
                        onCollection = { tab ->
                            libraryTab = tab
                            screen = Screen.LIBRARY
                            // The lists live in the core, so they need a room to
                            // be read at all — raise one while the page opens.
                            room.inRoom {}
                        },
                    )

                    Screen.QUEUE -> QueueScreen(room)
                    Screen.LIBRARY -> LibraryScreen(
                        room = room,
                        library = library,
                        likes = likes,
                        tab = libraryTab,
                        onTab = { libraryTab = it },
                        raising = raising,
                        onChanged = { library = it },
                        onOpenPlaylist = { openPlaylist = it },
                    )
                    Screen.ROOM -> RoomScreen(
                        settings,
                        snapshot,
                        running,
                        update = update,
                        onUpdate = { update = it },
                        onLogin = { loginOpen = true },
                    ) { host ->
                        val absent = settings.missing
                        if (absent.isEmpty()) {
                            SyncService.start(context, settings.configJson(host), host)
                        } else {
                            SyncHolder.say("не заполнено: ${absent.joinToString(", ")}")
                        }
                    }
                }
            }
        }

        AnimatedVisibility(
            visible = playerOpen && snapshot?.track != null,
            enter = slideInVertically(tween(320, easing = FastOutSlowInEasing)) { it },
            exit = slideOutVertically(tween(260)) { it },
        ) {
            FullPlayer(
                room = room,
                onClose = { playerOpen = false },
                onQueue = {
                    playerOpen = false
                    screen = Screen.QUEUE
                },
                onLyrics = { lyricsOpen = true },
                onArtist = { track ->
                    playerOpen = false
                    openArtist = track
                },
                onSimilar = { track ->
                    playerOpen = false
                    openSimilar = track
                },
            )
        }

        AnimatedVisibility(
            visible = lyricsOpen,
            enter = slideInVertically(tween(320, easing = FastOutSlowInEasing)) { it },
            exit = slideOutVertically(tween(260)) { it },
        ) {
            LyricsScreen(room, onClose = { lyricsOpen = false })
        }

        if (loginOpen) {
            LoginScreen(
                onClose = { loginOpen = false },
                onToken = { token ->
                    loginOpen = false
                    settings.yandexToken = token
                    SyncHolder.say(
                        if (running) {
                            "вход выполнен — переподключитесь к комнате, чтобы он заработал"
                        } else {
                            "вход выполнен"
                        },
                    )
                },
            )
        }
    }
}

// ---------------------------------------------------------------- navigation

@Composable
private fun BottomNav(current: Screen, onSelect: (Screen) -> Unit) {
    NavigationBar(containerColor = Bg, tonalElevation = 0.dp) {
        for (screen in Screen.entries) {
            NavigationBarItem(
                selected = screen == current,
                onClick = { onSelect(screen) },
                icon = { Icon(screen.icon, contentDescription = null, modifier = Modifier.size(24.dp)) },
                label = { Text(screen.label, fontSize = 11.sp) },
                colors = NavigationBarItemDefaults.colors(
                    selectedIconColor = Accent,
                    selectedTextColor = Color.White,
                    indicatorColor = Color.Transparent,
                    unselectedIconColor = Dim,
                    unselectedTextColor = Dim,
                ),
            )
        }
    }
}

/// What the core and the commands have to say, above the player for a few
/// seconds. On the room page it also stays in the status block.
@Composable
private fun Toast(message: String?) {
    var shown by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(message) {
        // A cleared message clears the toast too: «подключаюсь…» is withdrawn
        // this way once the room answers, and must not hang on until the timer.
        if (message.isNullOrBlank()) {
            shown = null
            return@LaunchedEffect
        }
        shown = message
        delay(6_000)
        shown = null
    }
    AnimatedVisibility(visible = shown != null, enter = fadeIn(), exit = fadeOut()) {
        Text(
            shown ?: "",
            color = Color.White,
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 4.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(Surface3)
                .clickable { shown = null }
                .padding(horizontal = 14.dp, vertical = 10.dp),
        )
    }
}

// ---------------------------------------------------------------- home

@Composable
private fun HomeScreen(
    room: Room,
    library: Library?,
    likes: Likes?,
    update: Release?,
    onRoom: () -> Unit,
    onCollection: (LibraryTab) -> Unit,
    onOpenAlbum: (AlbumInfo) -> Unit,
) {
    var query by rememberSaveable { mutableStateOf("") }
    var results by remember { mutableStateOf(emptyList<TrackInfo>()) }
    var albums by remember { mutableStateOf(emptyList<AlbumInfo>()) }
    var suggest by remember { mutableStateOf<Suggest?>(null) }

    fun search(text: String = query) {
        if (text.isBlank()) return
        suggest = null
        // Searching goes through the core, so it needs a room like everything else.
        room.inRoom {
            room.scope.launch {
                Commands.search(text)
                    .onSuccess {
                        results = it
                        if (it.isEmpty()) SyncHolder.say("ничего не найдено")
                    }
                    .onFailure { error -> SyncHolder.say(error.message) }
            }
            // The albums the same words find, as a row of cards above the tracks.
            room.scope.launch { albums = Commands.searchAlbums(text) }
        }
    }

    // Restarted on every keystroke, which is what makes the pause a pause: the
    // previous run is cancelled before it asks for anything. Below
    // [LIVE_SEARCH_FROM] characters nothing is asked at all — the search key on
    // the keyboard still works.
    LaunchedEffect(query) {
        val typed = query.trim()
        if (typed.length < LIVE_SEARCH_FROM) {
            suggest = null
            return@LaunchedEffect
        }
        delay(TYPING_PAUSE_MS)
        search(typed)
        // Suggestions are decoration, so unlike the search they do not raise a
        // room of their own: they appear once there is one.
        suggest = Commands.suggest(typed).takeIf { !it.isEmpty }
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item { Logo(room) }

        update?.let { release -> item(key = "update") { UpdateCard(release) } }

        if (!room.running) {
            item {
                Card {
                    Text("Вы не в комнате", fontWeight = FontWeight.Bold, fontSize = 18.sp)
                    Text(
                        "Музыка играет только в комнате — одновременно на всех её устройствах.",
                        color = Dim,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    Spacer(Modifier.height(4.dp))
                    PrimaryButton("Войти в комнату") { onRoom() }
                }
            }
        }

        item {
            SearchField(
                value = query,
                onValue = { query = it },
                enabled = true,
                onClear = { query = ""; suggest = null; results = emptyList(); albums = emptyList() },
                onSearch = { search() },
            )
        }

        // The dropdown Yandex draws while you type: its best guess, then the
        // queries to try. Part of the page rather than a floating panel — on a
        // phone there is nothing to float over.
        suggest?.let { found ->
            found.best?.let { best ->
                item(key = "best") {
                    // An album opens; anything else is searched for.
                    SuggestBest(best) {
                        val album = best.album
                        if (album != null) {
                            suggest = null
                            onOpenAlbum(album)
                        } else {
                            query = best.query
                            search(best.query)
                        }
                    }
                }
            }
            items(found.suggestions, key = { "s$it" }) { line ->
                SuggestLine(line) { query = line; search(line) }
            }
        }

        if (albums.isNotEmpty()) {
            item { SectionTitle("Альбомы") }
            item(key = "albums") {
                // A row that scrolls sideways, so the tracks stay in sight below.
                LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(albums, key = { "al${it.id}" }) { album ->
                        AlbumCard(album) { onOpenAlbum(album) }
                    }
                }
            }
        }

        if (results.isNotEmpty()) {
            item { SectionTitle("Результаты поиска") }
            itemsIndexed(results, key = { index, track -> "r${track.trackId}$index" }) { index, track ->
                TrackRow(
                    track = track,
                    room = room,
                    onClick = { room.playFrom(results, index) },
                )
            }
        }

        item {
            WaveHero(
                // Not gated on being in a room: pressing it raises one here.
                enabled = true,
                playing = room.snapshot?.playing == true,
                station = room.snapshot?.station,
                feeding = room.snapshot?.feeding == true,
                onPlay = { room.load("wave", "", replace = true) },
                onStop = { room.send("stop_wave") },
            )
        }

        item {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Tile(
                    title = "Мне нравится",
                    meta = likes?.tracks?.size?.let { if (it > 0) tracksWord(it) else "пока пусто" } ?: "—",
                    art = LikesGradient,
                    icon = AppIcons.Heart,
                    modifier = Modifier.weight(1f),
                ) { onCollection(LibraryTab.LIKES) }
                Tile(
                    title = "Скачанное",
                    meta = library?.tracks?.size?.let { if (it > 0) tracksWord(it) else "пока пусто" } ?: "—",
                    art = OfflineGradient,
                    icon = AppIcons.Download,
                    modifier = Modifier.weight(1f),
                ) { onCollection(LibraryTab.ALL) }
            }
        }
    }
}

@Composable
private fun Logo(room: Room) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier
                .size(32.dp)
                .clip(CircleShape)
                .background(Brush.sweepGradient(listOf(Accent, Color(0xFFFF7A2E), Color(0xFFFF3D6E), Accent))),
            contentAlignment = Alignment.Center,
        ) {
            Icon(AppIcons.Note, null, tint = Color.Black, modifier = Modifier.size(18.dp))
        }
        Spacer(Modifier.width(10.dp))
        Text("ym-sync", color = Accent, fontWeight = FontWeight.ExtraBold, fontSize = 22.sp)
        Spacer(Modifier.weight(1f))
        room.snapshot?.let { snapshot ->
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .clip(CircleShape)
                    .background(Surface1)
                    .padding(horizontal = 10.dp, vertical = 6.dp),
            ) {
                Box(
                    Modifier
                        .size(8.dp)
                        .clip(CircleShape)
                        .background(if (snapshot.connected) Good else Bad),
                )
                Spacer(Modifier.width(6.dp))
                Text("${snapshot.peers}", color = Color.White, fontSize = 13.sp)
            }
        }
    }
}

/// «Моя волна»: slow coloured blobs, as in the Yandex app. They drift faster
/// while music plays.
@Composable
private fun WaveHero(
    enabled: Boolean,
    playing: Boolean,
    station: String?,
    feeding: Boolean,
    onPlay: () -> Unit,
    onStop: () -> Unit,
) {
    val transition = rememberInfiniteTransition(label = "wave")
    val period = if (playing) 6_000 else 14_000
    val phase by transition.animateFloat(
        initialValue = 0f,
        targetValue = (2 * Math.PI).toFloat(),
        animationSpec = infiniteRepeatable(tween(period, easing = LinearEasing), RepeatMode.Restart),
        label = "phase",
    )

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(210.dp)
            .clip(RoundedCornerShape(24.dp))
            .background(Color(0xFF09090B))
            .clickable(enabled = enabled, onClick = onPlay),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.fillMaxSize()) {
            val blobs = listOf(
                Triple(Color(0xFFFF3D6E), Offset(0.3f, 0.2f), 0f),
                Triple(Color(0xFFFFB800), Offset(0.72f, 0.45f), 2.1f),
                Triple(Color(0xFF8A3DFF), Offset(0.45f, 0.95f), 4.2f),
            )
            for ((color, anchor, shift) in blobs) {
                val center = Offset(
                    size.width * anchor.x + kotlin.math.cos(phase + shift) * size.width * 0.08f,
                    size.height * anchor.y + kotlin.math.sin(phase + shift) * size.height * 0.12f,
                )
                val radius = size.minDimension * (0.75f + 0.1f * kotlin.math.sin(phase * 2 + shift))
                drawCircle(
                    brush = Brush.radialGradient(
                        listOf(color.copy(alpha = 0.85f), color.copy(alpha = 0f)),
                        center = center,
                        radius = radius,
                    ),
                    radius = radius,
                    center = center,
                )
            }
        }
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(AppIcons.Play, null, tint = Color.White, modifier = Modifier.size(34.dp))
                Spacer(Modifier.width(8.dp))
                Text("Моя волна", color = Color.White, fontSize = 32.sp, fontWeight = FontWeight.ExtraBold)
            }
            Text(
                "бесконечный поток по вашему вкусу",
                color = Color.White.copy(alpha = 0.75f),
                style = MaterialTheme.typography.bodyMedium,
            )
            // The wave is room-wide, but only its feeder can refill it — so only
            // the feeder is offered the off switch.
            if (station != null) {
                Spacer(Modifier.height(12.dp))
                Text(
                    if (feeding) "играет · выключить" else "волну ведёт другое устройство",
                    color = Color.White,
                    fontSize = 13.sp,
                    modifier = Modifier
                        .clip(CircleShape)
                        .background(Color.Black.copy(alpha = 0.4f))
                        .clickable(enabled = feeding, onClick = onStop)
                        .padding(horizontal = 14.dp, vertical = 6.dp),
                )
            }
        }
    }
}

@Composable
private fun Tile(
    title: String,
    meta: String,
    art: Brush,
    icon: ImageVector,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    // Art above the text rather than beside it: two tiles share a phone's width,
    // and a title squeezed beside a picture is cut to «Мне нрав…».
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(16.dp))
            .background(Surface1)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(12.dp),
    ) {
        Box(
            Modifier
                .size(48.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(art),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, null, tint = Color.White, modifier = Modifier.size(24.dp))
        }
        Spacer(Modifier.height(10.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                title,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            Icon(AppIcons.Chevron, null, tint = Dim, modifier = Modifier.size(18.dp))
        }
        Text(meta, color = Dim, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/// The row at the top of the dropdown: a picture, a name and what it is.
@Composable
private fun SuggestBest(best: BestMatch, onClick: () -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onClick)
            .padding(8.dp),
    ) {
        CoverArt(
            url = best.coverUrl(100),
            size = 48.dp,
            // An artist is a face, an album is a cover: the shape says which.
            corner = if (best.kind == "artist") 24.dp else 8.dp,
        )
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(best.name, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                if (best.subtitle.isEmpty()) best.kindLabel else "${best.kindLabel} · ${best.subtitle}",
                color = Dim,
                fontSize = 13.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/// One suggested query.
@Composable
private fun SuggestLine(line: String, onClick: () -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 10.dp),
    ) {
        Icon(AppIcons.Search, null, tint = Dim, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(12.dp))
        Text(line, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/// One album in the search results' row: pressing it opens the album.
@Composable
private fun AlbumCard(album: AlbumInfo, onClick: () -> Unit) {
    Column(
        verticalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier
            .width(140.dp)
            .clip(RoundedCornerShape(14.dp))
            .clickable(onClick = onClick)
            .padding(4.dp),
    ) {
        CoverArt(url = album.coverUrl(300), size = 132.dp, corner = 12.dp)
        Text(album.title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(
            listOfNotNull(album.artist.ifBlank { null }, album.year?.toString()).joinToString(" · "),
            color = Dim,
            fontSize = 12.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/// «Кино · 1988 · 11 треков», leaving out whatever Yandex did not say.
private fun albumFacts(album: AlbumInfo, tracks: Int?): String =
    listOfNotNull(
        album.artist.ifBlank { null },
        album.year?.toString(),
        (album.trackCount ?: tracks)?.let { tracksWord(it) },
    ).joinToString(" · ")

/// An album opened from search. The head is drawn at once from what the card
/// already knew; the tracks follow from Yandex. Nothing plays until the round
/// button, «в очередь» or a track is pressed.
@Composable
private fun AlbumScreen(album: AlbumInfo, room: Room, onBack: () -> Unit) {
    var tracks by remember(album.id) { mutableStateOf<List<TrackInfo>?>(null) }
    TrackListPage(
        key = "album:${album.id}",
        eyebrow = "АЛЬБОМ",
        title = album.title,
        facts = albumFacts(album, tracks?.size),
        coverUrl = album.coverUrl(400),
        room = room,
        onBack = onBack,
        load = { Commands.albumTracks(album.id) },
        onLoaded = { tracks = it },
    )
}

/// One of the account's playlists, on the same page an album gets.
@Composable
private fun PlaylistScreen(playlist: PlaylistInfo, room: Room, onBack: () -> Unit) {
    var count by remember(playlist.kind) { mutableStateOf<Int?>(null) }
    var confirmDelete by remember { mutableStateOf(false) }
    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("Удалить плейлист «${playlist.title}»?") },
            text = { Text("Он удалится только с этого телефона. Треки останутся.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmDelete = false
                    room.scope.launch {
                        Commands.playlistOp { put("op", "delete"); put("kind", playlist.kind) }
                            .onSuccess { SyncHolder.say("плейлист «${playlist.title}» удалён"); onBack() }
                            .onFailure { SyncHolder.say(it.message) }
                    }
                }) { Text("Удалить", color = Bad) }
            },
            dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text("Отмена") } },
            containerColor = Surface2,
        )
    }
    TrackListPage(
        key = "playlist:${playlist.owner}:${playlist.kind}",
        eyebrow = if (playlist.isLocal) "ПЛЕЙЛИСТ НА ТЕЛЕФОНЕ" else "ПЛЕЙЛИСТ",
        title = playlist.title,
        facts = tracksWord(count ?: playlist.trackCount),
        coverUrl = playlist.coverUrl(400),
        room = room,
        onBack = onBack,
        load = { Commands.playlistTracks(playlist.owner, playlist.kind) },
        onLoaded = { count = it.size },
        onDelete = if (playlist.isLocal) ({ confirmDelete = true }) else null,
        onRemove = if (playlist.isLocal) {
            { track ->
                Commands.playlistOp {
                    put("op", "remove"); put("kind", playlist.kind); put("track_id", track.trackId)
                }.onFailure { SyncHolder.say(it.message) }.isSuccess
            }
        } else {
            null
        },
    )
}

/// An artist's page: the portrait, how many listen, and their tracks most
/// popular first. Opened by pressing the artist in the player.
@Composable
private fun ArtistScreen(track: TrackInfo, room: Room, onBack: () -> Unit, onOpenAlbum: (AlbumInfo) -> Unit) {
    var artist by remember(track.trackId) { mutableStateOf<ArtistInfo?>(null) }
    var albums by remember(track.trackId) { mutableStateOf<List<AlbumInfo>>(emptyList()) }
    TrackListPage(
        key = "artist:${track.trackId}",
        eyebrow = "ИСПОЛНИТЕЛЬ",
        title = artist?.name ?: track.artist,
        facts = artist?.let { found ->
            listOfNotNull(
                found.monthlyListeners?.let { "${formatCount(it)} слушателей за месяц" },
                found.likes?.let { "${formatCount(it)} в «Мне нравится»" },
            ).joinToString(" · ")
        } ?: "",
        coverUrl = artist?.coverUrl(400),
        room = room,
        onBack = onBack,
        load = {
            Commands.artistPage(track.trackId).map { (found, tracks, foundAlbums) ->
                artist = found
                albums = foundAlbums
                tracks
            }
        },
        onLoaded = {},
        round = true,
        header = {
            if (albums.isNotEmpty()) {
                item {
                    Column {
                        Box(Modifier.padding(horizontal = 8.dp, vertical = 6.dp)) { SectionTitle("Альбомы") }
                        LazyRow(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            contentPadding = PaddingValues(horizontal = 8.dp),
                        ) {
                            items(albums, key = { it.id }) { album -> AlbumCard(album) { onOpenAlbum(album) } }
                        }
                        Box(Modifier.padding(horizontal = 8.dp, vertical = 6.dp)) { SectionTitle("Популярные треки") }
                    }
                }
            }
        },
    )
}

/// Tracks like the one playing, with an endless radio of them.
@Composable
private fun SimilarScreen(track: TrackInfo, room: Room, onBack: () -> Unit) {
    var count by remember(track.trackId) { mutableStateOf<Int?>(null) }
    TrackListPage(
        key = "similar:${track.trackId}",
        eyebrow = "ПОХОЖИЕ",
        title = track.title,
        facts = listOfNotNull(track.artist, count?.let { tracksWord(it) }).joinToString(" · "),
        coverUrl = track.coverUrl(400),
        room = room,
        onBack = onBack,
        load = { Commands.similar(track.trackId) },
        onLoaded = { count = it.size },
        extraActions = {
            GhostButton("Радио", AppIcons.Wave) {
                room.inRoom {
                    room.scope.launch {
                        val problem = Commands.send("radio") { put("track_id", track.trackId) }
                        SyncHolder.say(problem ?: "радио по треку «${track.title}» включено")
                    }
                }
            }
        },
    )
}

/// «1 873 455», grouped the way a Russian reader expects.
private fun formatCount(value: Long): String =
    java.text.NumberFormat.getIntegerInstance(java.util.Locale.forLanguageTag("ru")).format(value)

@Composable
private fun TrackListPage(
    key: String,
    eyebrow: String,
    title: String,
    facts: String,
    coverUrl: String?,
    room: Room,
    onBack: () -> Unit,
    load: suspend () -> Result<List<TrackInfo>>,
    onLoaded: (List<TrackInfo>) -> Unit,
    /// Offered on a playlist kept on this phone.
    onDelete: (() -> Unit)? = null,
    /// Takes a track out; answers whether it went. Offered on this phone's playlists.
    onRemove: (suspend (TrackInfo) -> Boolean)? = null,
    /// A round picture: an artist's portrait rather than a cover.
    round: Boolean = false,
    /// More buttons beside play and queue.
    extraActions: (@Composable () -> Unit)? = null,
    /// Rows between the head and the tracks.
    header: (LazyListScope.() -> Unit)? = null,
) {
    var tracks by remember(key) { mutableStateOf<List<TrackInfo>?>(null) }
    var problem by remember(key) { mutableStateOf<String?>(null) }

    LaunchedEffect(key) {
        room.inRoom {
            room.scope.launch {
                load()
                    .onSuccess { tracks = it; onLoaded(it) }
                    .onFailure { problem = it.message ?: "не удалось загрузить" }
            }
        }
    }
    val list = tracks.orEmpty()

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        item {
            TextButton(onClick = onBack) {
                Icon(
                    AppIcons.Chevron,
                    null,
                    tint = Dim,
                    modifier = Modifier
                        .size(20.dp)
                        .rotate(180f),
                )
                Text("Назад", color = Dim)
            }
        }

        item {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.padding(horizontal = 8.dp),
            ) {
                CoverArt(
                    url = coverUrl,
                    size = 120.dp,
                    corner = if (round) 60.dp else 14.dp,
                    modifier = Modifier.shadow(12.dp, RoundedCornerShape(14.dp)),
                )
                Spacer(Modifier.width(16.dp))
                Column(Modifier.weight(1f)) {
                    Text(eyebrow, color = Dim, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                    Text(
                        title,
                        fontSize = 24.sp,
                        fontWeight = FontWeight.ExtraBold,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(facts, color = Dim, fontSize = 13.sp)
                }
            }
        }

        item {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 12.dp),
            ) {
                RoundPlay(enabled = list.isNotEmpty()) { room.playFrom(list, 0) }
                GhostButton("Следующим", AppIcons.PlayNext, enabled = list.isNotEmpty()) {
                    room.playNext(list, "«$title»")
                }
                GhostButton("В очередь", AppIcons.Add, enabled = list.isNotEmpty()) {
                    room.enqueue(list)
                    SyncHolder.say("в очереди: «$title»")
                }
                onDelete?.let { delete ->
                    IconButton(onClick = delete) { Icon(AppIcons.Close, "удалить плейлист", tint = Bad) }
                }
                extraActions?.invoke()
            }
        }

        header?.invoke(this)

        when {
            problem != null -> item { Empty(problem ?: "") }
            tracks == null -> item { Empty("загружаю треки…") }
            list.isEmpty() -> item { Empty("здесь нет доступных треков") }
        }

        itemsIndexed(list, key = { index, track -> "at${track.trackId}$index" }) { index, track ->
            TrackRow(
                track = track,
                room = room,
                onClick = { room.playFrom(list, index) },
                extra = onRemove?.let { remove ->
                    {
                        IconButton(onClick = {
                            room.scope.launch {
                                if (remove(track)) tracks = tracks?.filter { it.trackId != track.trackId }
                            }
                        }) { Icon(AppIcons.Close, "убрать из плейлиста", tint = Dim, modifier = Modifier.size(20.dp)) }
                    }
                },
            )
        }
    }
}

@Composable
private fun SearchField(
    value: String,
    onValue: (String) -> Unit,
    enabled: Boolean,
    onClear: () -> Unit,
    onSearch: () -> Unit,
) {
    TextField(
        value = value,
        onValueChange = onValue,
        enabled = enabled,
        singleLine = true,
        placeholder = { Text("Трек, альбом, исполнитель", color = Dim) },
        leadingIcon = { Icon(AppIcons.Search, null, tint = Dim) },
        trailingIcon = {
            if (value.isNotEmpty()) {
                IconButton(onClick = onClear) {
                    Icon(AppIcons.Close, "очистить", tint = Dim, modifier = Modifier.size(20.dp))
                }
            }
        },
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { onSearch() }),
        shape = CircleShape,
        colors = TextFieldDefaults.colors(
            focusedContainerColor = Surface2,
            unfocusedContainerColor = Surface2,
            disabledContainerColor = Surface1,
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
            disabledIndicatorColor = Color.Transparent,
            cursorColor = Accent,
        ),
        modifier = Modifier.fillMaxWidth(),
    )
}

// ---------------------------------------------------------------- queue

@Composable
private fun QueueScreen(room: Room) {
    val snapshot = room.snapshot
    val queue = snapshot?.queue ?: emptyList()
    val track = snapshot?.track
    val cover = rememberCover(track, 400)
    val tint by animateColorAsState(cover?.tint ?: Surface2, tween(600), label = "tint")

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(bottom = 12.dp),
    ) {
        item {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(Brush.verticalGradient(listOf(tint.copy(alpha = 0.85f), Bg)))
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text("СЕЙЧАС ИГРАЕТ", color = Color.White.copy(alpha = 0.7f), fontSize = 12.sp, fontWeight = FontWeight.Bold)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    CoverBox(track, size = 112.dp, corner = 12.dp, pixels = 400)
                    Spacer(Modifier.width(16.dp))
                    Column(Modifier.weight(1f)) {
                        Text(
                            track?.title ?: "Тишина",
                            fontSize = 22.sp,
                            fontWeight = FontWeight.ExtraBold,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            track?.artist ?: "поставьте что-нибудь в очередь",
                            color = Color.White.copy(alpha = 0.8f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        queueNote(snapshot)?.let {
                            Text(it, color = Color.White.copy(alpha = 0.6f), fontSize = 12.sp)
                        }
                    }
                }
                // Keeping music here is per-device, so it sits with the queue
                // rather than with the room's controls.
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    GhostButton("Трек", AppIcons.Download, enabled = room.canDrive && track != null) {
                        room.scope.launch { Commands.send("download") { put("queue", false) } }
                    }
                    GhostButton("Всю очередь", AppIcons.Download, enabled = room.canDrive && queue.isNotEmpty()) {
                        room.scope.launch { Commands.send("download") { put("queue", true) } }
                    }
                    if ((snapshot?.downloadQueue ?: 0) > 0) {
                        TextButton(onClick = { room.send("cancel_downloads") }) {
                            Text("отменить", color = Color.White)
                        }
                    }
                }
            }
        }

        item {
            Box(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                SectionTitle("Далее", if (queue.isNotEmpty()) tracksWord(queue.size) else null)
            }
        }

        if (queue.isEmpty()) {
            item { Empty("Очередь пуста — поставьте что-нибудь с главной") }
        }

        items(queue.size, key = { "q${queue[it].trackId}$it" }) { index ->
            Box(Modifier.padding(horizontal = 8.dp)) {
                val current = index == (snapshot?.index ?: -1)
                TrackRow(
                    track = queue[index],
                    room = room,
                    current = current,
                    // Already in the queue: no button to add it again.
                    queueable = false,
                    showAdder = true,
                    onClick = { room.scope.launch { Commands.send("index") { put("index", index) } } },
                    extra = { QueueRowMenu(room, index, queue.size, current) },
                )
            }
        }
    }
}

private fun queueNote(snapshot: Snapshot?): String? {
    snapshot ?: return null
    return buildList {
        if (snapshot.queue.isNotEmpty()) add("${snapshot.index + 1} из ${snapshot.queue.size}")
        if (snapshot.loading) add("загрузка…")
        else if (snapshot.waiting) add("ждём, пока трек загрузится у всех…")
        snapshot.notice?.let { add(it) }
        if (snapshot.downloading != null) {
            add(if (snapshot.downloadQueue > 0) "скачиваю, ещё ${snapshot.downloadQueue}" else "скачиваю")
        }
    }.joinToString(" · ").ifEmpty { null }
}

// ---------------------------------------------------------------- collection

/// The three views of the collection.
private enum class LibraryTab(val label: String, val title: String) {
    ALL("всё скачанное", "Скачанное"),
    LIKES("мне нравится", "Мне нравится"),
    ALBUMS("по альбомам", "По альбомам"),
    PLAYLISTS("плейлисты", "Плейлисты"),
    HISTORY("история", "История"),
}

@Composable
private fun LibraryScreen(
    room: Room,
    library: Library?,
    likes: Likes?,
    tab: LibraryTab,
    onTab: (LibraryTab) -> Unit,
    /// A room is coming up for these lists; they are read from the core.
    raising: Boolean,
    onChanged: (Library?) -> Unit,
    onOpenPlaylist: (PlaylistInfo) -> Unit,
) {
    val downloaded = library?.tracks ?: emptyList()
    // Fetched once the tab is first opened: unlike the rest, these need Yandex.
    var playlists by remember { mutableStateOf<List<PlaylistInfo>?>(null) }
    var playlistsProblem by remember { mutableStateOf<String?>(null) }
    var playlistsAsked by remember { mutableStateOf(0) }
    var played by remember { mutableStateOf<List<Played>>(emptyList()) }
    LaunchedEffect(tab, room.running, room.snapshot?.historyRevision) {
        if (tab == LibraryTab.HISTORY && room.running) {
            Commands.history().onSuccess { played = it }
        }
    }
    LaunchedEffect(tab, room.running, playlistsAsked) {
        if (tab == LibraryTab.PLAYLISTS && room.running && playlists == null) {
            Commands.myPlaylists()
                .onSuccess { playlists = it; playlistsProblem = null }
                .onFailure { playlistsProblem = it.message ?: "не удалось загрузить плейлисты" }
        }
    }
    val likedTracks = likes?.tracks ?: emptyList()
    val shown: List<TrackInfo> = when (tab) {
        LibraryTab.LIKES -> likedTracks
        LibraryTab.PLAYLISTS -> emptyList()
        LibraryTab.HISTORY -> played.map { it.track }
        else -> downloaded.map { it.track }
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        item {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.padding(horizontal = 8.dp),
            ) {
                Box(
                    Modifier
                        .size(96.dp)
                        .shadow(12.dp, RoundedCornerShape(14.dp))
                        .clip(RoundedCornerShape(14.dp))
                        .background(
                            when (tab) {
                                LibraryTab.ALL -> OfflineGradient
                                LibraryTab.LIKES -> LikesGradient
                                LibraryTab.ALBUMS, LibraryTab.PLAYLISTS -> AlbumsGradient
                                LibraryTab.HISTORY -> OfflineGradient
                            },
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        when (tab) {
                            LibraryTab.ALL -> AppIcons.Download
                            LibraryTab.LIKES -> AppIcons.Heart
                            LibraryTab.ALBUMS -> AppIcons.Library
                            LibraryTab.PLAYLISTS -> AppIcons.Queue
                            LibraryTab.HISTORY -> AppIcons.History
                        },
                        null,
                        tint = Color.White,
                        modifier = Modifier.size(44.dp),
                    )
                }
                Spacer(Modifier.width(16.dp))
                Column(Modifier.weight(1f)) {
                    Text("КОЛЛЕКЦИЯ", color = Dim, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                    Text(tab.title, fontSize = 26.sp, fontWeight = FontWeight.ExtraBold)
                    Text(
                        when (tab) {
                            LibraryTab.LIKES -> tracksWord(likedTracks.size)
                            LibraryTab.PLAYLISTS -> playlists?.let { "${it.size} шт." } ?: ""
                            LibraryTab.HISTORY -> tracksWord(played.size)
                            else -> "${tracksWord(downloaded.size)} · ${librarySize(library)}"
                        },
                        color = Dim,
                        fontSize = 13.sp,
                    )
                }
            }
        }

        item {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 12.dp),
            ) {
                // Playing the whole collection is how you listen with no internet:
                // every one of the downloads comes off the disk.
                if (tab != LibraryTab.PLAYLISTS) {
                    RoundPlay(enabled = room.canDrive && shown.isNotEmpty()) {
                        room.enqueue(shown, replace = true)
                    }
                    GhostButton("В очередь", AppIcons.Add, enabled = room.canDrive && shown.isNotEmpty()) {
                        room.enqueue(shown)
                    }
                    // «Мне нравится» is the one view here not already on this phone.
                    if (tab == LibraryTab.LIKES) {
                        val cached = room.snapshot?.cached ?: emptySet()
                        val missing = likedTracks.filter { it.trackId !in cached }
                        GhostButton("Скачать", AppIcons.Download, enabled = room.canDrive && missing.isNotEmpty()) {
                            room.scope.launch {
                                val problem = Commands.send("download_tracks") { put("tracks", missing.toJsonArray()) }
                                SyncHolder.say(problem ?: "скачиваю «Мне нравится»: ${tracksWord(missing.size)}")
                            }
                        }
                    }
                    if (tab == LibraryTab.HISTORY) {
                        IconButton(onClick = {
                            room.scope.launch {
                                Commands.send("clear_history")?.let { SyncHolder.say(it) } ?: run { played = emptyList() }
                            }
                        }, enabled = room.canDrive && played.isNotEmpty()) {
                            Icon(AppIcons.Close, "очистить историю", tint = Color.White)
                        }
                    } else {
                        ImportButton(room, onChanged)
                    }
                } else {
                    IconButton(onClick = { playlists = null; playlistsAsked++ }, enabled = room.canDrive) {
                        Icon(AppIcons.Refresh, "перечитать с Яндекса", tint = Color.White)
                    }
                }
                // Only «Мне нравится» has anything to re-read: the other two views
                // are this disk, and the core watches that.
                if (tab == LibraryTab.LIKES) {
                    IconButton(onClick = { room.send("refresh_likes") }, enabled = room.canDrive) {
                        Icon(AppIcons.Refresh, "перечитать с Яндекса", tint = Color.White)
                    }
                }
            }
        }

        item {
            // Scrolls rather than wraps: a chip broken over three lines reads as
            // «по / альбома / м».
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 8.dp, vertical = 4.dp),
            ) {
                for (option in LibraryTab.entries) {
                    Chip(option.label, selected = tab == option) { onTab(option) }
                }
            }
        }

        if (!room.running) {
            item {
                Empty(
                    if (raising) {
                        "поднимаю комнату на этом телефоне…"
                    } else {
                        "Коллекция откроется, когда вы войдёте в комнату"
                    },
                )
            }
            return@LazyColumn
        }

        when (tab) {
            LibraryTab.ALL -> {
                if (downloaded.isEmpty()) {
                    item { Empty("Здесь пока пусто — скачивайте треки со страницы очереди") }
                }
                items(downloaded.size, key = { "c${downloaded[it].track.trackId}" }) { index ->
                    DownloadedRow(downloaded[index], room, onChanged) {
                        room.playFrom(downloaded.map { it.track }, index)
                    }
                }
            }

            LibraryTab.LIKES -> {
                if (likedTracks.isEmpty()) {
                    item { Empty("Список пуст или ещё не загружен — обновите, когда будет интернет") }
                }
                itemsIndexed(likedTracks, key = { index, track -> "l${track.trackId}$index" }) { index, track ->
                    TrackRow(track = track, room = room, onClick = { room.playFrom(likedTracks, index) })
                }
            }

            LibraryTab.ALBUMS -> albums(downloaded, room, onChanged)

            LibraryTab.HISTORY -> {
                if (played.isEmpty()) item { Empty("Здесь появится всё, что играло") }
                val tracks = played.map { it.track }
                itemsIndexed(played, key = { index, entry -> "h${entry.track.trackId}$index" }) { index, entry ->
                    TrackRow(
                        track = entry.track,
                        room = room,
                        trailing = whenPlayed(entry.atMs),
                        onClick = { room.playFrom(tracks, index) },
                    )
                }
            }

            LibraryTab.PLAYLISTS -> {
                val found = playlists
                when {
                    found == null && playlistsProblem != null -> item { Empty(playlistsProblem ?: "") }
                    found == null -> item { Empty("загружаю плейлисты…") }
                    found.isEmpty() -> item { Empty("Плейлистов пока нет — создайте его кнопкой «в плейлист» в плеере") }
                    else -> items(found.chunked(2).size) { row ->
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                        ) {
                            for (playlist in found.chunked(2)[row]) {
                                PlaylistCard(playlist, Modifier.weight(1f)) { onOpenPlaylist(playlist) }
                            }
                            if (found.chunked(2)[row].size == 1) Spacer(Modifier.weight(1f))
                        }
                    }
                }
            }
        }
    }
}

/// A playlist card in the collection's grid.
@Composable
private fun PlaylistCard(playlist: PlaylistInfo, modifier: Modifier, onClick: () -> Unit) {
    Column(
        verticalArrangement = Arrangement.spacedBy(6.dp),
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .clickable(onClick = onClick)
            .padding(4.dp),
    ) {
        Box(Modifier.fillMaxWidth().aspectRatio(1f)) {
            CoverArt(url = playlist.coverUrl(400), corner = 12.dp, modifier = Modifier.fillMaxSize())
        }
        Text(playlist.title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(
            if (playlist.isLocal) "на телефоне · ${tracksWord(playlist.trackCount)}" else tracksWord(playlist.trackCount),
            color = Dim,
            fontSize = 12.sp,
        )
    }
}

/// «14:05» today, «вчера», or the date.
private fun whenPlayed(ms: Long): String {
    val zone = java.time.ZoneId.systemDefault()
    val then = java.time.Instant.ofEpochMilli(ms).atZone(zone)
    val days = java.time.temporal.ChronoUnit.DAYS.between(then.toLocalDate(), java.time.LocalDate.now(zone))
    val ru = java.util.Locale.forLanguageTag("ru")
    return when (days) {
        0L -> then.format(java.time.format.DateTimeFormatter.ofPattern("HH:mm"))
        1L -> "вчера"
        else -> then.format(java.time.format.DateTimeFormatter.ofPattern("d MMM", ru))
    }
}

private fun LazyListScope.albums(
    downloaded: List<CachedTrack>,
    room: Room,
    onChanged: (Library?) -> Unit,
) {
    for ((album, entries) in albumGroups(downloaded)) {
        item(key = "a$album") {
            // The header plays the album, like an album card anywhere else; the
            // button beside it adds the whole album to the end of the queue.
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 14.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .clickable { room.playFrom(entries.map { it.track }, 0) }
                    .padding(start = 8.dp, top = 8.dp, bottom = 8.dp),
            ) {
                CoverBox(entries.firstOrNull { it.track.coverUri != null }?.track, size = 56.dp, corner = 10.dp)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(album, fontWeight = FontWeight.Bold, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(tracksWord(entries.size), color = Dim, fontSize = 13.sp)
                }
                IconButton(onClick = { room.enqueue(entries.map { it.track }) }) {
                    Icon(AppIcons.Add, "альбом в очередь", tint = Dim)
                }
            }
        }
        items(entries.size, key = { "ac${entries[it].track.trackId}" }) { index ->
            DownloadedRow(entries[index], room, onChanged) {
                room.playFrom(entries.map { it.track }, index)
            }
        }
    }
    if (downloaded.any { it.track.album == null }) {
        item { Empty("у части треков название альбома ещё не загружено — нужен интернет") }
    }
}

/// Adds files from the phone to the downloads.
///
/// The system picker hands back content URIs, which only this app may open, so the
/// bytes are read here and passed to the core. It cannot open what the Yandex
/// Music app downloaded: that app keeps its offline tracks encrypted.
@Composable
private fun ImportButton(room: Room, onChanged: (Library?) -> Unit) {
    val context = LocalContext.current
    var working by remember { mutableStateOf(false) }

    val pick = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenMultipleDocuments(),
    ) { uris ->
        if (uris.isEmpty()) return@rememberLauncherForActivityResult
        room.inRoom {
            // Set here, once the import is actually running, and not before the
            // room is up: a room that never comes up drops this action, and a flag
            // raised outside it would then never come down — the button would
            // stay disabled for good.
            working = true
            room.scope.launch {
                var added = 0
                var known = 0
                var failed = 0
                try {
                    for (uri in uris) {
                        val name = displayName(context, uri)
                        val data = withContext(Dispatchers.IO) {
                            runCatching {
                                context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                            }.getOrNull()
                        }
                        if (data == null) {
                            failed++
                            continue
                        }
                        Commands.importTrack(name, data)
                            .onSuccess { new -> if (new) added++ else known++ }
                            .onFailure { failed++ }
                    }
                    onChanged(Commands.library().getOrNull())
                } finally {
                    working = false
                }
                SyncHolder.say(
                    listOfNotNull(
                        "добавлено: $added",
                        "уже было: $known".takeIf { known > 0 },
                        "не вышло: $failed".takeIf { failed > 0 },
                    ).joinToString(" · "),
                )
            }
        }
    }

    IconButton(
        onClick = { pick.launch(arrayOf("audio/*")) },
        enabled = !working,
    ) {
        Icon(AppIcons.Add, "добавить файлы с телефона", tint = Color.White)
    }
}

/// The file's own name, for when its tags have none.
private fun displayName(context: android.content.Context, uri: android.net.Uri): String {
    val projection = arrayOf(android.provider.OpenableColumns.DISPLAY_NAME)
    context.contentResolver.query(uri, projection, null, null, null)?.use { cursor ->
        if (cursor.moveToFirst() && !cursor.isNull(0)) return cursor.getString(0)
    }
    return uri.lastPathSegment ?: "файл"
}

/// A downloaded track: plays off the disk, can be hearted, and carries the delete
/// that the other lists have no business offering.
@Composable
private fun DownloadedRow(
    entry: CachedTrack,
    room: Room,
    onChanged: (Library?) -> Unit,
    /// Plays this track, with the list it sits in as the queue.
    onPlay: () -> Unit,
) {
    TrackRow(
        track = entry.track,
        room = room,
        trailing = formatSize(entry.bytes),
        // The metadata was stored beside the audio, so this needs neither Yandex
        // nor a network at all.
        onClick = onPlay,
        extra = {
            IconButton(
                onClick = {
                    room.scope.launch {
                        Commands.send("forget") { put("track_id", entry.track.trackId) }
                        onChanged(Commands.library().getOrNull())
                    }
                },
            ) {
                Icon(AppIcons.Close, "удалить с устройства", tint = Dim, modifier = Modifier.size(20.dp))
            }
        },
    )
}

/// Downloads grouped by album: named albums first in alphabetical order, then
/// everything whose album name is not known yet, in one group at the end.
///
/// One group, not one per album id: with no name they would all be headed
/// «без названия альбома», and a dozen identical headers say less than a single
/// pile does. The names arrive with the next connection and they sort themselves.
private fun albumGroups(tracks: List<CachedTrack>): List<Pair<String, List<CachedTrack>>> {
    val groups = LinkedHashMap<String, MutableList<CachedTrack>>()
    for (entry in tracks) {
        groups.getOrPut(entry.track.album ?: UNNAMED_ALBUM) { mutableListOf() }.add(entry)
    }
    return groups.entries
        .map { (album, list) -> album to list.toList() }
        .sortedWith(compareBy({ if (it.first == UNNAMED_ALBUM) 1 else 0 }, { it.first }))
}

private const val UNNAMED_ALBUM = "без названия альбома"

private fun librarySize(library: Library?): String {
    val bytes = formatSize(library?.bytes ?: 0)
    val limit = library?.limitBytes ?: 0
    return if (limit > 0) "$bytes из ${formatSize(limit)}" else bytes
}

// ---------------------------------------------------------------- room

@Composable
private fun RoomScreen(
    settings: Settings,
    snapshot: Snapshot?,
    running: Boolean,
    update: Release?,
    onUpdate: (Release?) -> Unit,
    onLogin: () -> Unit,
    onEnter: (Boolean) -> Unit,
) {
    val context = LocalContext.current
    val message by SyncHolder.message.collectAsStateWithLifecycle()

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item {
            Column {
                Text("СОВМЕСТНОЕ ПРОСЛУШИВАНИЕ", color = Dim, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                Text("Комната", fontSize = 30.sp, fontWeight = FontWeight.ExtraBold)
                StatusLine(snapshot, message)
                if (running) {
                    val link = snapshot?.hosting ?: settings.relay
                    if (link.isNotBlank()) LinkRow(link, settings)
                }
            }
        }

        if (running) {
            item { ListenersCard(snapshot?.listeners ?: emptyList()) }
            item {
                Button(
                    onClick = { SyncService.stop(context) },
                    colors = ButtonDefaults.buttonColors(containerColor = Bad.copy(alpha = 0.16f), contentColor = Color(0xFFFF8A8E)),
                ) {
                    Icon(AppIcons.Power, null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text("Отключиться", fontWeight = FontWeight.Bold)
                }
            }
        } else {
            // A link and a password: by a link someone gave, by a new room in the
            // cloud, or holding the room on this phone.
            item { RoomCard(settings, onEnter) }
        }

        item { SettingsCard(settings, running, onLogin) }

        item { AboutCard(update, onUpdate) }
    }
}

/// The installed version, and a way to ask GitHub for a newer one by hand — the
/// check at launch is silent when it fails, so this is where to look when in doubt.
@Composable
private fun AboutCard(update: Release?, onUpdate: (Release?) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var checking by remember { mutableStateOf(false) }
    var answer by remember { mutableStateOf<String?>(null) }

    Card {
        Text("О приложении", fontWeight = FontWeight.Bold, fontSize = 17.sp)
        Text("ym-sync ${Updater.currentVersion(context)}", color = Dim)
        if (update != null) {
            UpdateCard(update)
        } else {
            GhostButton(if (checking) "Проверяю…" else "Проверить обновления", AppIcons.Refresh, enabled = !checking) {
                checking = true
                scope.launch {
                    val found = Updater.latest(context)
                    onUpdate(found)
                    answer = if (found == null) "это последняя версия — или GitHub сейчас недоступен" else null
                    checking = false
                }
            }
            answer?.let { Hint(it) }
        }
    }
}

/// A newer release: download it, then hand it to the system installer.
///
/// Kept here rather than started on its own: installing always asks the user, and
/// the first time also needs permission to install from this app, so the press
/// that starts it may need repeating after a trip to settings.
@Composable
private fun UpdateCard(release: Release) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var progress by remember { mutableStateOf<Float?>(null) }
    var downloaded by remember { mutableStateOf<java.io.File?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }

    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .background(Accent.copy(alpha = 0.12f))
            .padding(14.dp),
    ) {
        Icon(AppIcons.Download, null, tint = Accent, modifier = Modifier.size(28.dp))
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text("Доступна ${release.version}", color = Accent, fontWeight = FontWeight.Bold)
            Text(
                problem ?: progress?.let { "скачиваю ${(it * 100).toInt()}%" } ?: "обновление с GitHub",
                color = Accent.copy(alpha = 0.8f),
                fontSize = 13.sp,
            )
        }
        PrimaryButton("Обновить", enabled = progress == null) {
            problem = null
            val ready = downloaded
            if (ready != null) {
                // Already downloaded: this is the press after allowing installs.
                problem = Updater.install(context, ready)
                return@PrimaryButton
            }
            progress = 0f
            scope.launch {
                runCatching { Updater.download(context, release) { progress = it } }
                    .onSuccess { file ->
                        downloaded = file
                        problem = Updater.install(context, file)
                    }
                    .onFailure { problem = "не скачалось: ${it.message}" }
                progress = null
            }
        }
    }
}

@Composable
private fun StatusLine(snapshot: Snapshot?, message: String?) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        val text = when {
            snapshot == null -> "не подключено"
            else -> buildString {
                append("участников ${snapshot.peers}")
                snapshot.rttMs?.let { append(" · rtt $it мс") }
                if (snapshot.sharingPeers > 0) append(" · раздают ${snapshot.sharingPeers}")
                if (snapshot.downloading != null) {
                    append(
                        if (snapshot.downloadQueue > 0) {
                            " · скачиваю, ещё ${snapshot.downloadQueue}"
                        } else {
                            " · скачиваю"
                        },
                    )
                }
            }
        }
        Text(
            text,
            color = if (snapshot?.connected == true) Good else Dim,
            style = MaterialTheme.typography.bodyMedium,
        )
        // The address the others have to type in. Only known once the socket is
        // bound, which is why it comes from the snapshot and not the settings.
        snapshot?.hosting?.let {
            Text(
                "комната на этом телефоне",
                color = Accent,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier
                    .padding(top = 4.dp)
                    .clip(CircleShape)
                    .background(Accent.copy(alpha = 0.12f))
                    .padding(horizontal = 10.dp, vertical = 4.dp),
            )
        }
        // What the engine has to say — a skipped track, a station that stopped
        // answering — would otherwise never reach the screen.
        snapshot?.notice?.let {
            Text(it, color = Dim, style = MaterialTheme.typography.bodySmall)
        }
        message?.let {
            Text(it, color = Bad, style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** Which way into a room a password is being asked for. */
private enum class Way { JOIN, HOST, CREATE }

/** A password window: for what, with what in it, and why it is back. */
private data class Ask(val way: Way, val value: String, val error: String? = null)

/**
 * Getting into a room: by its link, by making one in the cloud, or by holding
 * one here. The link names the room; the password is asked for in a window,
 * and asked again — with what was typed — when the room says it is wrong.
 *
 * «Хостить» runs the room's relay on this phone, which is also what listening
 * with no internet looks like: the queue and the playhead need an authority,
 * and with nothing to dial the phone becomes it.
 */
@Composable
private fun RoomCard(settings: Settings, onEnter: (Boolean) -> Unit) {
    val context = LocalContext.current
    var relay by remember { mutableStateOf(settings.relay) }
    var cloudUrl by remember { mutableStateOf(settings.cloudUrl) }
    var searching by remember { mutableStateOf(false) }
    var found by remember { mutableStateOf(emptyList<FoundRoom>()) }
    var asking by remember { mutableStateOf<Ask?>(null) }
    // The attempt under way, to ask again if the room refuses the password.
    var attempt by remember { mutableStateOf<Ask?>(null) }
    val message by SyncHolder.message.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()

    LaunchedEffect(message) {
        val tried = attempt ?: return@LaunchedEffect
        if (message?.contains("неверный пароль", ignoreCase = true) == true) {
            attempt = null
            asking = tried.copy(error = "Неверный пароль — проверьте и попробуйте ещё раз.")
        }
    }

    asking?.let { ask ->
        PasswordDialog(
            ask = ask,
            onDismiss = { asking = null },
            onSubmit = { password ->
                asking = null
                settings.password = password
                attempt = ask.copy(value = password, error = null)
                onEnter(ask.way == Way.HOST)
            },
        )
    }

    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Card {
            Text("Комната в облаке", fontWeight = FontWeight.Bold, fontSize = 17.sp)
            Hint(
                "Не нужно держать включённым ни ПК, ни телефон: комната живёт на облачном " +
                    "сервере. Создайте её и нажмите «Пригласить» на странице комнаты.",
            )
            Field(cloudUrl, { cloudUrl = it; settings.cloudUrl = it.trim() }, "облачный сервер")
            PrimaryButton("Создать комнату в облаке") {
                val base = cloudUrl.trim()
                if (base.isEmpty()) {
                    SyncHolder.say("впишите адрес облачного сервера")
                    return@PrimaryButton
                }
                relay = Settings.linkTo(base, Settings.newRoomId())
                settings.relay = relay
                asking = Ask(Way.CREATE, Settings.newPassword())
            }
        }

        Card {
            Text("Подключиться", fontWeight = FontWeight.Bold, fontSize = 17.sp)
            Field(relay, { relay = it }, "ссылка на комнату")
            Hint("Вставьте приглашение для входа без пароля или обычный адрес комнаты.")

            // Fills the link in from the network, so nobody has to read an IP off
            // another screen and type it in.
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                GhostButton(if (searching) "Ищу…" else "Найти в сети", AppIcons.Search, enabled = !searching) {
                    searching = true
                    scope.launch {
                        Commands.findRooms()
                            .onSuccess { rooms ->
                                found = rooms
                                SyncHolder.say(
                                    if (rooms.isEmpty()) {
                                        "в сети никто не отвечает — комнату держит " +
                                            "ymsync-relay или участник, нажавший «Хостить»"
                                    } else {
                                        "нашлось комнат: ${rooms.size}"
                                    },
                                )
                            }
                            .onFailure { SyncHolder.say(it.message) }
                        searching = false
                    }
                }
                PrimaryButton("Подключиться") {
                    if (relay.isBlank()) {
                        SyncHolder.say("вставьте ссылку на комнату")
                    } else if (relay.trim().startsWith("ymsync:") || Regex("/invite/?#").containsMatchIn(relay)) {
                        parseInvitation(relay.trim())?.let {
                            relay = it.relay
                            SyncService.join(context, settings, it.relay, it.password)
                        }
                    } else {
                        settings.relay = relay.trim()
                        asking = Ask(Way.JOIN, settings.password)
                    }
                }
            }

            found.forEach { candidate ->
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(Surface2)
                        // A relay of another version would refuse us, so it is shown
                        // and disabled rather than hidden: that explains the situation.
                        .clickable(enabled = candidate.compatible) {
                            relay = if (candidate.room.isNotEmpty()) {
                                Settings.linkTo(candidate.relay, candidate.room)
                            } else {
                                candidate.relay
                            }
                            settings.relay = relay
                            SyncHolder.say("вписал ссылку на комнату")
                        }
                        .padding(12.dp),
                ) {
                    Icon(AppIcons.Devices, null, tint = if (candidate.compatible) Accent else Dim, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(10.dp))
                    Column(Modifier.weight(1f)) {
                        Text(candidate.room.ifEmpty { "комнат пока нет" }, fontWeight = FontWeight.SemiBold)
                        Text(
                            buildString {
                                append(candidate.relay)
                                if (candidate.listeners > 0) append(" · ${candidate.listeners}")
                                if (!candidate.compatible) append(" · другая версия")
                            },
                            color = Dim,
                            fontSize = 12.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }

        Card {
            Text("Держать комнату здесь", fontWeight = FontWeight.Bold, fontSize = 17.sp)
            Hint(
                "Комнату будет держать этот телефон: ссылка для остальных появится на этой " +
                    "странице. Так же выглядит и прослушивание скачанного без интернета.",
            )
            GhostButton("Хостить", AppIcons.Devices) {
                asking = Ask(Way.HOST, settings.password.ifBlank { Settings.newPassword() })
            }
        }
    }
}

/** The room's password, asked for in a window. */
@Composable
private fun PasswordDialog(ask: Ask, onDismiss: () -> Unit, onSubmit: (String) -> Unit) {
    var password by remember(ask) { mutableStateOf(ask.value) }
    val (title, hint, button) = when (ask.way) {
        Way.JOIN -> Triple("Пароль комнаты", "Его сообщает тот, кто дал ссылку.", "Войти")
        Way.HOST -> Triple("Пароль для комнаты", "Приглашение включает пароль. Для входа по обычному адресу сообщите его отдельно.", "Поднять комнату")
        Way.CREATE -> Triple("Пароль для новой комнаты", "Нажмите «Пригласить» в комнате.", "Создать")
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Surface2,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Field(password, { password = it }, "пароль")
                Hint(hint)
                ask.error?.let { Text(it, color = Bad, style = MaterialTheme.typography.bodySmall) }
            }
        },
        confirmButton = {
            TextButton(enabled = password.isNotBlank(), onClick = { onSubmit(password.trim()) }) {
                Text(button, color = Accent, fontWeight = FontWeight.Bold)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("Отмена", color = Dim) }
        },
    )
}

/** The link to the room, to hand out with the password. */
@Composable
private fun LinkRow(link: String, settings: Settings) {
    val context = LocalContext.current
    val externalRoom = link.startsWith("https://", ignoreCase = true) ||
        link.startsWith("wss://", ignoreCase = true)
    if (!externalRoom) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.padding(top = 6.dp),
        ) {
            Text(
                "ссылка: $link",
                color = Good,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.weight(1f),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            TextButton(onClick = {
                val clipboard = context.getSystemService(android.content.ClipboardManager::class.java)
                clipboard?.setPrimaryClip(android.content.ClipData.newPlainText("ym-sync", link))
                SyncHolder.say("ссылка скопирована — отправьте её вместе с паролем")
            }) { Text("Копировать адрес", color = Accent) }
        }
    }
    PrimaryButton("Пригласить") {
        when (val result = parseReply(Native.createInvite(link, settings.room, settings.password))) {
            is NativeResult.Failed -> SyncHolder.say(result.message)
            is NativeResult.Ok -> {
                val invite = result.value.getString("link")
                val send = Intent(Intent.ACTION_SEND).apply {
                    type = "text/plain"
                    putExtra(Intent.EXTRA_TEXT, invite)
                }
                context.startActivity(Intent.createChooser(send, "Пригласить в комнату"))
            }
        }
    }
}

/// Who is in the room, by the names they chose.
@Composable
private fun ListenersCard(listeners: List<Listener>) {
    Card {
        Text("Кто в комнате", fontWeight = FontWeight.Bold, fontSize = 17.sp)
        if (listeners.isEmpty()) Hint("список придёт от комнаты через секунду")
        for (listener in listeners) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    Modifier
                        .size(32.dp)
                        .clip(CircleShape)
                        .background(Surface3),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        listener.name.trim().take(1).uppercase().ifEmpty { "?" },
                        color = Accent,
                        fontWeight = FontWeight.Bold,
                    )
                }
                Spacer(Modifier.width(12.dp))
                Text(listener.name.ifBlank { "без имени" }, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                if (listener.you) {
                    Text(
                        "вы",
                        color = Accent,
                        fontSize = 12.sp,
                        modifier = Modifier
                            .clip(CircleShape)
                            .background(Accent.copy(alpha = 0.12f))
                            .padding(horizontal = 10.dp, vertical = 3.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun SettingsCard(settings: Settings, running: Boolean, onLogin: () -> Unit) {
    val scope = rememberCoroutineScope()
    var yandexToken by remember { mutableStateOf(settings.yandexToken) }
    var autoCache by remember { mutableStateOf(settings.autoCache) }
    var cacheLimit by remember { mutableStateOf(settings.cacheLimitGb.toString()) }
    var name by remember { mutableStateOf(settings.name) }
    // The token can change under this card: the login page writes it.
    LaunchedEffect(Unit) { yandexToken = settings.yandexToken }

    Card {
        Text("Настройки", fontWeight = FontWeight.Bold, fontSize = 17.sp)
        Field(name, { name = it.take(32); settings.name = name }, "ваш ник в комнате")
        Hint("Пусто — будет «${settings.displayName}».")
        if (running) {
            GhostButton("Сообщить комнате", AppIcons.User) {
                scope.launch {
                    Commands.send("name") { put("name", settings.displayName) }
                        ?.let { SyncHolder.say(it) } ?: SyncHolder.say("ник: ${settings.displayName}")
                }
            }
        }

        HorizontalDivider(color = Surface3)

        EqualizerSettings(settings, running)

        HorizontalDivider(color = Surface3)

        Text(
            if (settings.yandexToken.isBlank()) "Вход в Яндекс не выполнен" else "Вход в Яндекс выполнен",
            color = if (settings.yandexToken.isBlank()) Dim else Good,
        )
        PrimaryButton(
            if (settings.yandexToken.isBlank()) "Войти через Яндекс" else "Войти в другой аккаунт",
            AppIcons.User,
            onClick = onLogin,
        )
        Field(yandexToken, { yandexToken = it; settings.yandexToken = it }, "или вставьте токен", secret = true)
        Hint("У каждого устройства свой аккаунт с Плюсом. В эмуляторе релей на компьютере доступен как 10.0.2.2")

        HorizontalDivider(color = Surface3)

        SettingSwitch(
            label = "оставлять всё, что играет",
            hint = "иначе на телефоне остаётся только скачанное кнопками «Трек» и «Всю очередь».",
            checked = autoCache,
            onChange = { autoCache = it; settings.autoCache = it },
        )
        Field(
            cacheLimit,
            { typed ->
                cacheLimit = typed.filter { it.isDigit() || it == '.' }
                // 0 means no limit, and an unreadable value must not be silently
                // taken for one.
                settings.cacheLimitGb = cacheLimit.toFloatOrNull() ?: settings.cacheLimitGb
            },
            "лимит на скачанное, ГБ (0 — без лимита)",
        )
        Hint(
            "Эти два применятся при следующем подключении: ядро читает настройки при " +
                "старте. Файлы лежат в ${settings.cacheDir} и удаляются вместе с приложением.",
        )
    }
}

/// The equaliser's five bands, with a few presets. This phone only; heard at
/// once while a room plays.
@Composable
private fun EqualizerSettings(settings: Settings, running: Boolean) {
    val scope = rememberCoroutineScope()
    var gains by remember { mutableStateOf(settings.equalizer) }
    val labels = listOf("60 Гц", "230 Гц", "910 Гц", "3,6 кГц", "14 кГц")
    val presets = listOf(
        "Ровно" to listOf(0f, 0f, 0f, 0f, 0f),
        "Бас" to listOf(6f, 4f, 0f, -1f, -1f),
        "Голос" to listOf(-2f, 0f, 3f, 3f, 0f),
        "Высокие" to listOf(-1f, -1f, 0f, 3f, 5f),
    )
    fun apply(next: List<Float>) {
        gains = next
        settings.equalizer = next
        if (running) {
            scope.launch {
                Commands.send("equalizer") { put("gains", org.json.JSONArray().apply { next.forEach { put(it.toDouble()) } }) }
            }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text("Эквалайзер", fontWeight = FontWeight.Bold)
        Row(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.horizontalScroll(rememberScrollState()),
        ) {
            for ((name, preset) in presets) Chip(name, selected = gains == preset) { apply(preset) }
        }
        labels.forEachIndexed { index, label ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(label, color = Dim, fontSize = 12.sp, modifier = Modifier.width(56.dp))
                Slider(
                    value = gains[index],
                    onValueChange = { value ->
                        apply(gains.toMutableList().also { it[index] = kotlin.math.round(value) })
                    },
                    valueRange = -12f..12f,
                    modifier = Modifier.weight(1f),
                )
                Text(
                    "${if (gains[index] > 0) "+" else ""}${gains[index].toInt()} дБ",
                    fontSize = 12.sp,
                    modifier = Modifier.width(48.dp),
                    textAlign = TextAlign.End,
                )
            }
        }
    }
}

/// A switch with the sentence that explains what it costs, because none of these
/// are obvious from a label alone.
@Composable
private fun SettingSwitch(
    label: String,
    hint: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
) {
    Column {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(label, modifier = Modifier.weight(1f))
            Switch(checked = checked, onCheckedChange = onChange)
        }
        Hint(hint)
    }
}

// ---------------------------------------------------------------- player

/// The strip above the bottom bar: what plays, and the two buttons you reach for
/// most. Pressing it opens the full player.
@Composable
private fun MiniPlayer(room: Room, onOpen: () -> Unit) {
    val snapshot = room.snapshot ?: return
    val track = snapshot.track ?: return
    val cover = rememberCover(track, 100)
    val tint by animateColorAsState(cover?.tint ?: Surface2, tween(600), label = "mini")
    val progress = if (snapshot.durationMs > 0) {
        (snapshot.positionMs.toFloat() / snapshot.durationMs).coerceIn(0f, 1f)
    } else {
        0f
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 8.dp, vertical = 4.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(Brush.horizontalGradient(listOf(tint.copy(alpha = 0.55f), Surface2)))
            .clickable(onClick = onOpen),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.padding(start = 8.dp, top = 8.dp, bottom = 6.dp),
        ) {
            CoverBox(track, size = 44.dp, corner = 8.dp)
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(track.title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    if (snapshot.loading) "загрузка…" else track.artist,
                    color = Color.White.copy(alpha = 0.7f),
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            // Beside the title rather than with the transport: the transport acts
            // on the room, this acts on the track and on this account.
            if (!track.isOwn) {
                HeartButton(snapshot.trackLiked) {
                    room.scope.launch { Commands.like(track, !snapshot.trackLiked)?.let { SyncHolder.say(it) } }
                }
            }
            IconButton(onClick = { room.send("toggle") }, enabled = room.canDrive) {
                Icon(if (snapshot.playing) AppIcons.Pause else AppIcons.Play, "пауза / продолжить", tint = Color.White)
            }
            IconButton(onClick = { room.send("next") }, enabled = room.canDrive) {
                Icon(AppIcons.Next, "следующий", tint = Color.White)
            }
        }
        Box(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp)
                .height(2.dp)
                .clip(CircleShape)
                .background(Color.White.copy(alpha = 0.2f)),
        ) {
            Box(
                Modifier
                    .fillMaxHeight()
                    .fillMaxWidth(progress)
                    .background(Color.White),
            )
        }
        Spacer(Modifier.height(6.dp))
    }
}

/// The full-screen player, painted in its cover's colour as the Yandex app does.
@Composable
private fun FullPlayer(
    room: Room,
    onClose: () -> Unit,
    onQueue: () -> Unit,
    onLyrics: () -> Unit,
    onArtist: (TrackInfo) -> Unit,
    onSimilar: (TrackInfo) -> Unit,
) {
    var choosing by remember { mutableStateOf(false) }
    room.snapshot?.track?.let { playing ->
        if (choosing) AddToPlaylistDialog(playing, room, onDone = { choosing = false })
    }
    val snapshot = room.snapshot ?: return
    val track = snapshot.track
    val cover = rememberCover(track, 800)
    val tint by animateColorAsState(cover?.tint ?: Color(0xFF3A3A44), tween(700), label = "full")

    var dragging by remember { mutableStateOf(false) }
    var dragged by remember { mutableFloatStateOf(0f) }
    val duration = snapshot.durationMs
    val position = snapshot.positionMs
    val progress = when {
        dragging -> dragged
        duration > 0 -> (position.toFloat() / duration.toFloat()).coerceIn(0f, 1f)
        else -> 0f
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(Brush.verticalGradient(listOf(tint, tint.copy(alpha = 0.6f).compositeOn(Bg), Bg)))
            // Swallows taps, so nothing behind the player reacts to them.
            .clickable(enabled = true, onClick = {}, indication = null, interactionSource = null)
            .systemBarsPadding()
            .padding(horizontal = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
            IconButton(onClick = onClose) {
                Icon(AppIcons.ChevronDown, "свернуть", tint = Color.White, modifier = Modifier.size(30.dp))
            }
            Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                Text("Сейчас играет", color = Color.White.copy(alpha = 0.7f), fontSize = 13.sp)
                Text(
                    track?.album ?: (if (snapshot.queue.isNotEmpty()) "${snapshot.index + 1} из ${snapshot.queue.size}" else ""),
                    color = Color.White,
                    fontSize = 14.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            IconButton(onClick = onQueue) {
                Icon(AppIcons.Queue, "очередь", tint = Color.White)
            }
        }

        Spacer(Modifier.weight(1f))

        CoverBox(
            track,
            corner = 16.dp,
            pixels = 800,
            modifier = Modifier
                .fillMaxWidth()
                .widthIn(max = 420.dp)
                .aspectRatio(1f)
                .shadow(24.dp, RoundedCornerShape(16.dp)),
        )

        Spacer(Modifier.weight(1f))

        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(
                    track?.title ?: "—",
                    color = Color.White,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (track?.isOwn == true) {
                        Icon(
                            AppIcons.File,
                            "свой файл — не из Яндекс Музыки",
                            tint = OwnFile,
                            modifier = Modifier.padding(end = 6.dp).size(18.dp),
                        )
                    }
                    Text(
                        track?.artist ?: "",
                        color = Color.White.copy(alpha = 0.7f),
                        fontSize = 17.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        // The artist's page — not for an own file, which Yandex
                        // knows nothing about.
                        modifier = Modifier.clickable(enabled = track != null && !track.isOwn) {
                            track?.let(onArtist)
                        },
                    )
                }
            }
            if (track != null) {
                IconButton(onClick = { choosing = true }) {
                    Icon(AppIcons.PlaylistAdd, "в плейлист", tint = Color.White, modifier = Modifier.size(26.dp))
                }
                if (!track.isOwn) {
                    HeartButton(snapshot.trackLiked, size = 28.dp, idle = Color.White) {
                        room.scope.launch { Commands.like(track, !snapshot.trackLiked)?.let { SyncHolder.say(it) } }
                    }
                }
            }
        }

        Spacer(Modifier.height(12.dp))

        Slider(
            value = progress,
            enabled = room.canDrive && duration > 0,
            onValueChange = { dragging = true; dragged = it },
            onValueChangeFinished = {
                dragging = false
                room.scope.launch {
                    Commands.send("seek") { put("to_ms", (dragged * duration).toLong()) }
                }
            },
            colors = SliderDefaults.colors(
                thumbColor = Color.White,
                activeTrackColor = Color.White,
                inactiveTrackColor = Color.White.copy(alpha = 0.25f),
            ),
            modifier = Modifier.fillMaxWidth(),
        )
        Row(Modifier.fillMaxWidth()) {
            Text(
                when {
                    snapshot.loading -> "загрузка…"
                    snapshot.waiting -> "ждём, пока трек загрузится у всех…"
                    else -> formatMs(if (dragging) (dragged * duration).toLong() else position)
                },
                color = Color.White.copy(alpha = 0.7f),
                fontSize = 12.sp,
            )
            Spacer(Modifier.weight(1f))
            Text(formatMs(duration), color = Color.White.copy(alpha = 0.7f), fontSize = 12.sp)
        }

        Spacer(Modifier.height(12.dp))

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceEvenly,
            modifier = Modifier.fillMaxWidth(),
        ) {
            IconButton(onClick = { room.toggleShuffle() }, enabled = room.canDrive) {
                Icon(
                    AppIcons.Shuffle,
                    if (snapshot.shuffle) "перемешано" else "перемешать",
                    tint = if (snapshot.shuffle) Accent else Color.White.copy(alpha = 0.6f),
                    modifier = Modifier.size(24.dp),
                )
            }
            IconButton(onClick = { room.send("prev") }, enabled = room.canDrive, modifier = Modifier.size(56.dp)) {
                Icon(AppIcons.Prev, "предыдущий", tint = Color.White, modifier = Modifier.size(36.dp))
            }
            Box(
                Modifier
                    .size(76.dp)
                    .clip(CircleShape)
                    .background(Color.White)
                    .clickable(enabled = room.canDrive) { room.send("toggle") },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    if (snapshot.playing) AppIcons.Pause else AppIcons.Play,
                    "пауза / продолжить",
                    tint = Color.Black,
                    modifier = Modifier.size(36.dp),
                )
            }
            IconButton(onClick = { room.send("next") }, enabled = room.canDrive, modifier = Modifier.size(56.dp)) {
                Icon(AppIcons.Next, "следующий", tint = Color.White, modifier = Modifier.size(36.dp))
            }
            IconButton(onClick = { room.cycleRepeat() }, enabled = room.canDrive) {
                Icon(
                    if (snapshot.repeat == "one") AppIcons.RepeatOne else AppIcons.Repeat,
                    when (snapshot.repeat) {
                        "all" -> "повтор очереди"
                        "one" -> "повтор трека"
                        else -> "повтор выключен"
                    },
                    tint = if (snapshot.repeat != "off") Accent else Color.White.copy(alpha = 0.6f),
                    modifier = Modifier.size(24.dp),
                )
            }
        }

        Spacer(Modifier.height(20.dp))

        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .fillMaxWidth()
                .padding(bottom = 16.dp),
        ) {
            IconButton(
                onClick = { room.scope.launch { Commands.send("download") { put("queue", false) } } },
                enabled = room.canDrive && track != null,
            ) {
                Icon(
                    if (track != null && track.trackId in snapshot.cached) AppIcons.Disk else AppIcons.Download,
                    "скачать трек",
                    tint = if (track != null && track.trackId in snapshot.cached) Good else Color.White.copy(alpha = 0.8f),
                )
            }
            IconButton(onClick = { track?.let(onSimilar) }, enabled = track != null && !track.isOwn) {
                Icon(AppIcons.Similar, "похожие", tint = Color.White.copy(alpha = 0.8f))
            }
            IconButton(onClick = onLyrics, enabled = track != null) {
                Icon(AppIcons.Lyrics, "текст песни", tint = Color.White.copy(alpha = 0.8f))
            }
            Spacer(Modifier.weight(1f))
            snapshot.driftMs?.let { drift ->
                val magnitude = kotlin.math.abs(drift)
                Text(
                    "рассинхрон ${if (drift > 0) "+" else ""}$drift мс",
                    fontSize = 12.sp,
                    color = when {
                        magnitude < 100 -> Good
                        magnitude < 300 -> Warn
                        else -> Bad
                    },
                    modifier = Modifier
                        .clip(CircleShape)
                        .background(Color.Black.copy(alpha = 0.3f))
                        .padding(horizontal = 10.dp, vertical = 4.dp),
                )
            }
            Spacer(Modifier.weight(1f))
            Text(
                "${snapshot.peers}",
                color = Color.White.copy(alpha = 0.8f),
                fontSize = 13.sp,
            )
            Icon(
                AppIcons.Devices,
                "участников",
                tint = Color.White.copy(alpha = 0.8f),
                modifier = Modifier
                    .padding(start = 6.dp, end = 12.dp)
                    .size(20.dp),
            )
        }
    }
}

/// The gradient's middle stop, flattened onto the background so the fade does
/// not show the page through it.
private fun Color.compositeOn(background: Color): Color {
    val a = alpha
    return Color(
        red = red * a + background.red * (1 - a),
        green = green * a + background.green * (1 - a),
        blue = blue * a + background.blue * (1 - a),
    )
}

// ---------------------------------------------------------------- queue

/// Up, down and out, for one row of the room's queue. A phone has no mouse to
/// drag with, so the row's menu does the moving.
@Composable
private fun QueueRowMenu(room: Room, index: Int, size: Int, current: Boolean) {
    var open by remember { mutableStateOf(false) }
    fun send(action: String, build: org.json.JSONObject.() -> Unit) {
        open = false
        room.scope.launch { Commands.send(action, build)?.let { SyncHolder.say(it) } }
    }
    Box {
        IconButton(onClick = { open = true }) { Icon(AppIcons.More, "ещё", tint = Dim, modifier = Modifier.size(22.dp)) }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }, containerColor = Surface2) {
            if (index > 0) {
                DropdownMenuItem(text = { Text("Выше") }, onClick = { send("move") { put("from", index); put("to", index - 1) } })
            }
            if (index < size - 1) {
                DropdownMenuItem(text = { Text("Ниже") }, onClick = { send("move") { put("from", index); put("to", index + 1) } })
            }
            if (!current) {
                DropdownMenuItem(
                    text = { Text("Убрать из очереди") },
                    leadingIcon = { Icon(AppIcons.Close, null, tint = Color.White) },
                    onClick = { send("remove") { put("index", index) } },
                )
            }
        }
    }
}

// ---------------------------------------------------------------- playlists

/// Picks a playlist for the playing track, or makes a new one on this phone.
@Composable
private fun AddToPlaylistDialog(track: TrackInfo, room: Room, onDone: () -> Unit) {
    var playlists by remember { mutableStateOf<List<PlaylistInfo>?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    var name by remember { mutableStateOf("") }
    LaunchedEffect(Unit) {
        Commands.myPlaylists()
            .onSuccess { playlists = it }
            .onFailure { problem = it.message; playlists = emptyList() }
    }
    fun add(playlist: PlaylistInfo) {
        room.scope.launch {
            Commands.playlistOp {
                put("op", "add"); put("owner", playlist.owner); put("kind", playlist.kind); put("track", track.toJson())
            }
                .onSuccess { SyncHolder.say("${it.optString("message")}: «${playlist.title}»") }
                .onFailure { SyncHolder.say(it.message) }
            onDone()
        }
    }
    AlertDialog(
        onDismissRequest = onDone,
        containerColor = Surface2,
        title = { Text("Добавить в плейлист") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                val found = playlists
                when {
                    found == null -> Text("загружаю плейлисты…", color = Dim)
                    found.isEmpty() -> Text(problem ?: "плейлистов пока нет — создайте первый ниже", color = Dim)
                }
                LazyColumn(Modifier.heightIn(max = 280.dp)) {
                    items(found.orEmpty()) { playlist ->
                        // Yandex takes only its own tracks into its playlists.
                        val allowed = playlist.isLocal || !track.isOwn
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .clickable(enabled = allowed) { add(playlist) }
                                .padding(horizontal = 8.dp, vertical = 10.dp),
                        ) {
                            Text(
                                playlist.title,
                                color = if (allowed) Color.White else Dim,
                                modifier = Modifier.weight(1f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(if (playlist.isLocal) "на телефоне" else "Яндекс", color = Dim, fontSize = 12.sp)
                        }
                    }
                }
                HorizontalDivider(color = Surface3)
                Field(name, { name = it.take(80) }, "новый плейлист на телефоне")
            }
        },
        confirmButton = {
            TextButton(enabled = name.isNotBlank(), onClick = {
                room.scope.launch {
                    Commands.playlistOp { put("op", "create"); put("title", name); put("track", track.toJson()) }
                        .onSuccess { SyncHolder.say("создан плейлист «${name.trim()}» с этим треком") }
                        .onFailure { SyncHolder.say(it.message) }
                    onDone()
                }
            }) { Text("Создать") }
        },
        dismissButton = { TextButton(onClick = onDone) { Text("Отмена") } },
    )
}

// ---------------------------------------------------------------- lyrics

/// The words of what is playing, following the music where Yandex has timings.
@Composable
private fun LyricsScreen(room: Room, onClose: () -> Unit) {
    val snapshot = room.snapshot
    val track = snapshot?.track
    var lyrics by remember(track?.trackId) { mutableStateOf<Lyrics?>(null) }
    var state by remember(track?.trackId) { mutableStateOf("ищу текст…") }

    LaunchedEffect(track?.trackId) {
        val id = track?.trackId ?: run { state = "сейчас ничего не играет"; return@LaunchedEffect }
        Commands.lyrics(id)
            .onSuccess { found ->
                lyrics = found
                if (found == null) state = "у этого трека нет текста"
            }
            .onFailure { state = "не удалось загрузить текст: ${it.message}" }
    }

    val lines = lyrics?.takeIf { it.synced }?.lines.orEmpty()
    val position = snapshot?.positionMs ?: 0
    val lit = lines.indexOfLast { it.atMs <= position }
    val list = rememberLazyListState()
    LaunchedEffect(lit) {
        if (lit >= 0) list.animateScrollToItem((lit - 2).coerceAtLeast(0))
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(Bg)
            .clickable(enabled = true, onClick = {}, indication = null, interactionSource = null)
            .systemBarsPadding()
            .padding(horizontal = 20.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
            IconButton(onClick = onClose) {
                Icon(AppIcons.ChevronDown, "свернуть", tint = Color.White, modifier = Modifier.size(30.dp))
            }
            Column(Modifier.weight(1f)) {
                Text(track?.title ?: "—", fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(track?.artist ?: "", color = Dim, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        val found = lyrics
        when {
            found == null -> Empty(state)
            found.synced -> LazyColumn(state = list, modifier = Modifier.weight(1f)) {
                itemsIndexed(lines) { index, line ->
                    Text(
                        line.text.ifBlank { "♪" },
                        fontSize = 24.sp,
                        fontWeight = FontWeight.Bold,
                        color = if (index == lit) Color.White else Color.White.copy(alpha = 0.35f),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(enabled = room.canDrive) {
                                room.scope.launch { Commands.send("seek") { put("to_ms", line.atMs) } }
                            }
                            .padding(vertical = 6.dp),
                    )
                }
                if (found.writers.isNotEmpty()) {
                    item { Hint("Авторы: ${found.writers.joinToString(", ")}") }
                }
            }
            else -> LazyColumn(modifier = Modifier.weight(1f)) {
                item { Text(found.text, fontSize = 18.sp, lineHeight = 30.sp) }
                if (found.writers.isNotEmpty()) {
                    item { Hint("Авторы: ${found.writers.joinToString(", ")}") }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- login

/// Where the sign-in starts: Yandex's own page, for the client id the Яндекс
/// Музыка apps use, so the token it hands back works with the music API.
private const val LOGIN_URL =
    "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d"

/// The token in a redirect like `https://music.yandex.ru/#access_token=…&…`.
private fun tokenFromRedirect(url: String?): String? {
    val fragment = url?.substringAfter('#', "")?.takeIf { it.isNotEmpty() } ?: return null
    return fragment.split('&')
        .map { it.split('=', limit = 2) }
        .firstOrNull { it.size == 2 && it[0] == "access_token" }
        ?.get(1)
        ?.takeIf { it.isNotEmpty() }
}

/// Yandex's sign-in in a WebView. The password goes to Yandex's page and nowhere
/// else; only the token in the final redirect is taken, before that page loads.
@Composable
private fun LoginScreen(onClose: () -> Unit, onToken: (String) -> Unit) {
    var taken by remember { mutableStateOf(false) }
    val take: (String?) -> Boolean = { url ->
        val token = tokenFromRedirect(url)
        if (token != null && !taken) {
            taken = true
            onToken(token)
        }
        token != null
    }
    Column(
        Modifier
            .fillMaxSize()
            .background(Bg)
            .systemBarsPadding(),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(8.dp)) {
            IconButton(onClick = onClose) { Icon(AppIcons.Close, "закрыть", tint = Color.White) }
            Text("Вход в Яндекс", fontWeight = FontWeight.Bold, fontSize = 17.sp)
        }
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { context ->
                android.webkit.WebView(context).apply {
                    @android.annotation.SuppressLint("SetJavaScriptEnabled")
                    settings.javaScriptEnabled = true
                    settings.domStorageEnabled = true
                    webViewClient = object : android.webkit.WebViewClient() {
                        override fun shouldOverrideUrlLoading(
                            view: android.webkit.WebView,
                            request: android.webkit.WebResourceRequest,
                        ): Boolean = take(request.url.toString())

                        override fun onPageStarted(view: android.webkit.WebView, url: String?, favicon: android.graphics.Bitmap?) {
                            if (take(url)) view.stopLoading()
                        }
                    }
                    loadUrl(LOGIN_URL)
                }
            },
        )
    }
}

// ---------------------------------------------------------------- rows

/// Where a track would come from, when that costs no internet: this device's own
/// disk, or somebody else's in the room.
private enum class Mark { NONE, DISK, LAN }

private fun markFor(snapshot: Snapshot?, trackId: String): Mark = when {
    snapshot == null -> Mark.NONE
    trackId in snapshot.cached -> Mark.DISK
    trackId in snapshot.onLan -> Mark.LAN
    else -> Mark.NONE
}

@Composable
private fun TrackRow(
    track: TrackInfo,
    room: Room,
    current: Boolean = false,
    /// Replaces the duration on the right, where size matters more.
    trailing: String? = null,
    /// Offers «в очередь». Off on the queue's own rows, which are queued already.
    queueable: Boolean = true,
    /// Says who queued it — on the room's queue.
    showAdder: Boolean = false,
    extra: (@Composable () -> Unit)? = null,
    onClick: () -> Unit,
) {
    val mark = room.mark(track.trackId)
    // The heart is its own button beside the row rather than inside it: a row is
    // already a button, and one inside another is neither valid nor tappable.
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(if (current) Accent.copy(alpha = 0.08f) else Color.Transparent)
            // Not gated on being in a room: pressing a track raises one.
            .clickable(onClick = onClick)
            .padding(start = 8.dp, top = 6.dp, bottom = 6.dp),
    ) {
        CoverBox(track, size = 48.dp, corner = 8.dp) {
            if (current) {
                Box(
                    Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.5f)),
                    contentAlignment = Alignment.Center,
                ) {
                    Equaliser(playing = room.snapshot?.playing == true)
                }
            }
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(
                track.title,
                color = if (current) Accent else Color.White,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (track.isOwn) MarkIcon(AppIcons.File, OwnFile, "свой файл — не из Яндекс Музыки")
                when (mark) {
                    Mark.DISK -> MarkIcon(AppIcons.Disk, Good, "есть на этом устройстве")
                    Mark.LAN -> MarkIcon(AppIcons.Lan, Accent, "есть у кого-то в комнате")
                    Mark.NONE -> {}
                }
                Text(
                    if (showAdder && track.addedBy != null) "${track.artist} · поставил(а) ${track.addedBy}" else track.artist,
                    color = Dim,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Text(
            trailing ?: formatMs(track.durationMs),
            color = Dim,
            fontSize = 12.sp,
            modifier = Modifier.padding(start = 8.dp),
        )
        // A phone has no hover, so the button that the desktop shows on hover is
        // simply always there: pressing the row plays, this adds to the end.
        if (queueable) {
            var menu by remember { mutableStateOf(false) }
            Box {
                IconButton(onClick = { menu = true }) {
                    Icon(AppIcons.More, "ещё", tint = Dim, modifier = Modifier.size(22.dp))
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, containerColor = Surface2) {
                    DropdownMenuItem(
                        text = { Text("Играть следующим") },
                        leadingIcon = { Icon(AppIcons.PlayNext, null, tint = Color.White) },
                        onClick = {
                            menu = false
                            room.playNext(listOf(track), "${track.artist} — ${track.title}")
                        },
                    )
                    DropdownMenuItem(
                        text = { Text("В очередь") },
                        leadingIcon = { Icon(AppIcons.Add, null, tint = Color.White) },
                        onClick = {
                            menu = false
                            room.addToQueue(track)
                        },
                    )
                }
            }
        }
        if (track.isOwn) {
            // A like is Yandex's; the column stays so rows line up.
            Spacer(Modifier.size(48.dp))
        } else {
            HeartButton(track.trackId in room.likedIds) { room.like(track) }
        }
        extra?.invoke()
    }
}

@Composable
private fun MarkIcon(icon: ImageVector, tint: Color, description: String) {
    Icon(
        icon,
        description,
        tint = tint,
        modifier = Modifier
            .padding(end = 4.dp)
            .size(14.dp),
    )
}

/// The playing row's three bouncing bars. They hold still while paused.
@Composable
private fun Equaliser(playing: Boolean) {
    val transition = rememberInfiniteTransition(label = "eq")
    val bars = (0..2).map { index ->
        transition.animateFloat(
            initialValue = 0.2f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(
                tween(420 + index * 130, easing = FastOutSlowInEasing),
                RepeatMode.Reverse,
            ),
            label = "bar$index",
        )
    }
    Row(
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.Bottom,
        modifier = Modifier.height(16.dp),
    ) {
        bars.forEachIndexed { index, bar ->
            val height = if (playing) bar.value else listOf(0.5f, 0.8f, 0.35f)[index]
            Box(
                Modifier
                    .width(3.dp)
                    .fillMaxHeight(height)
                    .background(Accent, RoundedCornerShape(1.dp)),
            )
        }
    }
}

/// «Мне нравится» for one track. Per account, not per room: pressing it changes
/// what Yandex holds for this token and nothing for the other listeners.
@Composable
private fun HeartButton(liked: Boolean, size: Dp = 22.dp, idle: Color = Dim, onClick: () -> Unit) {
    IconButton(onClick = onClick) {
        Icon(
            if (liked) AppIcons.Heart else AppIcons.HeartOutline,
            if (liked) "убрать из «Мне нравится»" else "в «Мне нравится»",
            tint = if (liked) Bad else idle,
            modifier = Modifier.size(size),
        )
    }
}

// ---------------------------------------------------------------- covers

/// Loads a track's cover, keyed by its address so a row reused for another track
/// does not keep the old picture.
@Composable
private fun rememberCover(track: TrackInfo?, pixels: Int): Cover? {
    val url = track?.coverUrl(pixels)
    val cover by produceState(Covers.peek(url), url) {
        value = url?.let { Covers.load(it) }
    }
    return cover
}

@Composable
private fun CoverBox(
    track: TrackInfo?,
    modifier: Modifier = Modifier,
    size: Dp? = null,
    corner: Dp = 8.dp,
    pixels: Int = 200,
    overlay: @Composable BoxScope.() -> Unit = {},
) {
    CoverArt(track?.coverUrl(pixels), modifier, size, corner, overlay)
}

/// A cover box drawn from an address rather than from a track: the search
/// dropdown's best match has one of its own.
@Composable
private fun CoverArt(
    url: String?,
    modifier: Modifier = Modifier,
    size: Dp? = null,
    corner: Dp = 8.dp,
    overlay: @Composable BoxScope.() -> Unit = {},
) {
    val cover by produceState(Covers.peek(url), url) { value = url?.let { Covers.load(it) } }
    val image = cover?.image
    Box(
        modifier = modifier
            .then(if (size != null) Modifier.size(size) else Modifier)
            .clip(RoundedCornerShape(corner))
            .background(Surface3),
        contentAlignment = Alignment.Center,
    ) {
        if (image != null) {
            Image(
                bitmap = image,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Icon(
                AppIcons.Note,
                null,
                tint = Color.White.copy(alpha = 0.5f),
                modifier = Modifier.fillMaxSize(0.4f),
            )
        }
        overlay()
    }
}

// ---------------------------------------------------------------- small parts

@Composable
private fun Card(content: @Composable () -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .background(Surface1)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) { content() }
}

@Composable
private fun SectionTitle(text: String, note: String? = null) {
    Row(verticalAlignment = Alignment.Bottom) {
        Text(text, fontSize = 20.sp, fontWeight = FontWeight.Bold)
        note?.let {
            Spacer(Modifier.width(8.dp))
            Text(it, color = Dim, fontSize = 13.sp, modifier = Modifier.padding(bottom = 2.dp))
        }
    }
}

@Composable
private fun Empty(text: String) {
    Text(
        text,
        color = Dim,
        textAlign = TextAlign.Center,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 24.dp, vertical = 28.dp),
    )
}

@Composable
private fun Hint(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = Dim)
}

@Composable
private fun Chip(label: String, selected: Boolean, onClick: () -> Unit) {
    FilterChip(
        selected = selected,
        onClick = onClick,
        label = { Text(label, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false) },
        shape = CircleShape,
        border = null,
        colors = FilterChipDefaults.filterChipColors(
            containerColor = Surface2,
            labelColor = Dim,
            selectedContainerColor = Color.White,
            selectedLabelColor = Color.Black,
        ),
    )
}

@Composable
private fun Field(value: String, onValue: (String) -> Unit, label: String, secret: Boolean = false) {
    OutlinedTextField(
        value = value,
        onValueChange = onValue,
        label = { Text(label) },
        singleLine = true,
        shape = RoundedCornerShape(12.dp),
        colors = fieldColors(),
        visualTransformation = if (secret) PasswordVisualTransformation() else androidx.compose.ui.text.input.VisualTransformation.None,
        modifier = Modifier.fillMaxWidth(),
    )
}

@Composable
private fun fieldColors() = OutlinedTextFieldDefaults.colors(
    focusedContainerColor = Surface2,
    unfocusedContainerColor = Surface2,
    focusedBorderColor = Accent,
    unfocusedBorderColor = Color.Transparent,
    focusedLabelColor = Accent,
    cursorColor = Accent,
)

@Composable
private fun PrimaryButton(text: String, icon: ImageVector? = null, enabled: Boolean = true, onClick: () -> Unit) {
    Button(
        onClick = onClick,
        enabled = enabled,
        colors = ButtonDefaults.buttonColors(containerColor = Accent, contentColor = AccentInk),
        contentPadding = PaddingValues(horizontal = 18.dp, vertical = 10.dp),
        modifier = Modifier.heightIn(min = 44.dp),
    ) {
        icon?.let {
            Icon(it, null, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(6.dp))
        }
        Text(text, fontWeight = FontWeight.Bold)
    }
}

@Composable
private fun GhostButton(text: String, icon: ImageVector? = null, enabled: Boolean = true, onClick: () -> Unit) {
    Button(
        onClick = onClick,
        enabled = enabled,
        colors = ButtonDefaults.buttonColors(
            containerColor = Color.White.copy(alpha = 0.1f),
            contentColor = Color.White,
            disabledContainerColor = Color.White.copy(alpha = 0.05f),
            disabledContentColor = Color.White.copy(alpha = 0.35f),
        ),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
        modifier = Modifier.heightIn(min = 44.dp),
    ) {
        icon?.let {
            Icon(it, null, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(6.dp))
        }
        Text(text, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun RoundPlay(enabled: Boolean, onClick: () -> Unit) {
    Box(
        Modifier
            .size(56.dp)
            .clip(CircleShape)
            .background(if (enabled) Accent else Accent.copy(alpha = 0.35f))
            .clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(AppIcons.Play, "играть всё", tint = AccentInk, modifier = Modifier.size(28.dp))
    }
}

/** «1 трек», «3 трека», «25 треков». */
private fun tracksWord(count: Int): String {
    val tens = count % 100
    val ones = count % 10
    return when {
        tens in 11..14 -> "$count треков"
        ones == 1 -> "$count трек"
        ones in 2..4 -> "$count трека"
        else -> "$count треков"
    }
}
