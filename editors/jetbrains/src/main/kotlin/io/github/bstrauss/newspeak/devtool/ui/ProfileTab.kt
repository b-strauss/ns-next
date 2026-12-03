package io.github.bstrauss.newspeak.devtool.ui

import com.intellij.openapi.Disposable
import com.intellij.openapi.project.Project
import com.intellij.ui.JBSplitter
import com.intellij.ui.components.JBScrollPane
import com.intellij.ui.table.TableView
import com.intellij.util.ui.ColumnInfo
import com.intellij.util.ui.ListTableModel
import io.github.bstrauss.newspeak.NewspeakBundle
import io.github.bstrauss.newspeak.devtool.model.Body
import io.github.bstrauss.newspeak.devtool.model.ENTRY_WAY
import io.github.bstrauss.newspeak.devtool.model.ProfileSite
import io.github.bstrauss.newspeak.devtool.model.SourceRange
import io.github.bstrauss.newspeak.devtool.model.TraceRun
import java.awt.BorderLayout
import java.awt.event.MouseAdapter
import java.awt.event.MouseEvent
import javax.swing.JPanel

/** A way of the Profile tab: its name, its [total] over every batch, and how many [sites] it was counted at. */
data class WayRow(val way: String, val total: Long, val sites: Int)

/**
 * A site of the Profile tab: the [body] and instruction [at] the profile
 * counted at, both null for a count of no site, its [method]'s name, its
 * [place] in the source -- empty where the run does not place it --, its
 * way, its [receiver]'s application, empty for none, and its [count] over
 * every batch.
 */
data class SiteRow(
    val body: Int?,
    val at: Int?,
    val method: String,
    val place: String,
    val way: String,
    val receiver: String,
    val count: Long,
)

/** A column of one of the Profile tab's tables: its title's [key], the order it sorts by, and the value it shows of a row. */
private class ProfileColumn<Row>(val key: String, val comparator: Comparator<Row>, val value: (Row) -> Any)

private fun <Row> columnInfos(columns: List<ProfileColumn<Row>>): Array<ColumnInfo<Row, *>> = columns.map { column ->
    object : ColumnInfo<Row, Any>(NewspeakBundle.message(column.key)) {
        override fun valueOf(item: Row): Any = column.value(item)

        override fun getComparator(): Comparator<Row> = column.comparator
    }
}.toTypedArray()

/**
 * The Profile tab: the ways the run's profile counted, each with its
 * total and the number of its sites, the most counted first, and below
 * them the sites, every batch the runtime delivered summed, the most
 * counted first -- a site its method, its place, its way and its
 * receiver --; a way selected shows its sites alone, and a double click
 * on a site opens its source: a send at its call, another instruction at
 * its statement, an entry at its body (`siteRange`). Both tables sort by
 * every column.
 */
class ProfileTab(private val project: Project, val run: TraceRun, parent: Disposable) : JPanel(BorderLayout()) {
    private val wayColumns = listOf(
        ProfileColumn<WayRow>("devtool.profile.column.way", compareBy(WayRow::way)) { row -> row.way },
        ProfileColumn("devtool.profile.column.total", compareBy(WayRow::total)) { row -> row.total },
        ProfileColumn("devtool.profile.column.sites", compareBy(WayRow::sites)) { row -> row.sites },
    )

    private val siteColumns = listOf(
        ProfileColumn<SiteRow>("devtool.profile.column.method", compareBy(SiteRow::method)) { row -> row.method },
        ProfileColumn("devtool.profile.column.place", compareBy(SiteRow::place)) { row -> row.place },
        ProfileColumn("devtool.profile.column.way", compareBy(SiteRow::way)) { row -> row.way },
        ProfileColumn("devtool.profile.column.receiver", compareBy(SiteRow::receiver)) { row -> row.receiver },
        ProfileColumn("devtool.profile.column.count", compareBy(SiteRow::count)) { row -> row.count },
    )

    /** The ways, which every batch of the run replaces. */
    val ways = ListTableModel(columnInfos(wayColumns), wayRows())

    val waysTable = TableView(ways)

    /** The sites of the ways selected, of every way while none is, which every batch and selection replaces. */
    val sites = ListTableModel(columnInfos(siteColumns), siteRows())

    val sitesTable = TableView(sites)

    /** Whether the ways are being replaced, which clears their selection only until it is restored. */
    private var replacingWays = false

    /** The run's [TraceRun.profileVersion] the tables were made at: a batch that left the sums as they were rebuilds nothing. */
    private var shownVersion = run.profileVersion

    init {
        waysTable.selectionModel.addListSelectionListener { event ->
            if (!event.valueIsAdjusting && !replacingWays) sites.items = siteRows()
        }
        sitesTable.addMouseListener(
            object : MouseAdapter() {
                override fun mouseClicked(event: MouseEvent) {
                    if (event.clickCount == 2) sitesTable.selectedObject?.let(::open)
                }
            },
        )
        val splitter = JBSplitter(true, WAYS_PROPORTION).apply {
            firstComponent = JBScrollPane(waysTable)
            secondComponent = JBScrollPane(sitesTable)
        }
        add(splitter, BorderLayout.CENTER)
        sayWhyEmpty()
        run.onChanged(parent) {
            sayWhyEmpty()
            if (run.profileVersion != shownVersion) refresh()
        }
    }

    /** Opens [row]'s source; a count of no site and a body the run does not place open nothing. */
    fun open(row: SiteRow) {
        val body = row.body ?: return
        navigateTo(project, run, body) { described -> siteRange(described, row.at, row.way) }
    }

    /** Selects the sites of the method [body] and scrolls to the first, among the sites shown. */
    fun select(body: Int) {
        sitesTable.selection = sites.items.filter { row -> row.body != null && rootOf(run, row.body) == body }
        val index = sitesTable.selectedRow
        if (index >= 0) sitesTable.scrollRectToVisible(sitesTable.getCellRect(index, 0, true))
    }

    /**
     * What an empty table says: that the run does not trace the profile,
     * where its header says so, and otherwise that nothing was delivered
     * yet -- the runtime delivers its counts at each stop and at the run's
     * end, so a run between them shows none.
     */
    private fun sayWhyEmpty() {
        val key = if (run.traces(PROFILE) == false && !run.hasProfile) "devtool.profile.untraced" else "devtool.profile.waiting"
        val text = NewspeakBundle.message(key)
        waysTable.emptyText.text = text
        sitesTable.emptyText.text = text
    }

    private fun refresh() {
        shownVersion = run.profileVersion
        val selectedWays = waysTable.selectedObjects.map { row -> row.way }.toSet()
        // A site is its instruction, way and receiver: another way at the same instruction is another row.
        val selectedSites = sitesTable.selectedObjects.map(::siteKey).toSet()
        replacingWays = true
        try {
            ways.items = wayRows()
            waysTable.selection = ways.items.filter { row -> row.way in selectedWays }
        } finally {
            replacingWays = false
        }
        sites.items = siteRows()
        sitesTable.selection = sites.items.filter { row -> siteKey(row) in selectedSites }
    }

    /** Every way, the most counted first: its total the `profile-total` records' sum, the sum of its sites' counts where none arrived. */
    private fun wayRows(): List<WayRow> {
        val sitesOfWay = run.profileSites.entries.groupBy { (site, _) -> site.way }
        val names = LinkedHashSet(run.profileWays.keys).apply { addAll(sitesOfWay.keys) }
        return names.map { way ->
            val own = sitesOfWay[way].orEmpty()
            WayRow(way, run.profileWays[way] ?: own.sumOf { (_, count) -> count }, own.size)
        }.sortedWith(compareByDescending(WayRow::total).thenBy(WayRow::way))
    }

    /** The sites of the selected ways, of every way where none is, the most counted first, ties in the order of their body, instruction, way and receiver, so that every batch ranks alike. */
    private fun siteRows(): List<SiteRow> {
        val selected = waysTable.selectedObjects.map { row -> row.way }.toSet()
        return run.profileSites.entries
            .filter { (site, _) -> selected.isEmpty() || site.way in selected }
            .sortedWith(
                compareByDescending<Map.Entry<ProfileSite, Long>> { (_, count) -> count }
                    .thenBy(nullsLast()) { (site, _) -> site.body }
                    .thenBy(nullsLast()) { (site, _) -> site.at }
                    .thenBy { (site, _) -> site.way }
                    .thenBy(nullsFirst()) { (site, _) -> site.receiver },
            )
            .map { (site, count) ->
                val body = site.body
                SiteRow(
                    body = body,
                    at = site.at,
                    method = body?.let { number -> bodyName(run, number) } ?: NewspeakBundle.message("devtool.profile.no.site"),
                    place = body?.let { number -> run.bodies[number] }?.let { described -> sitePlace(described, site.at, site.way) }.orEmpty(),
                    way = site.way,
                    receiver = site.receiver.orEmpty(),
                    count = count,
                )
            }
    }

    private fun siteKey(row: SiteRow) = ProfileSite(row.body, row.at, row.way, row.receiver)

    private companion object {
        const val PROFILE = "profile"

        /** The share of the tab's height the ways take. */
        const val WAYS_PROPORTION = 0.3f
    }
}

/**
 * Where the profile's count at the instruction [at] of [body] stands in
 * the source: an entry's -- a way of [ENTRY_WAY] -- at the body, a send's
 * at its call, another instruction's at the statement that holds it, and
 * one no statement holds at the body; null where the run does not place
 * it.
 */
fun siteRange(body: Body, at: Int?, way: String): SourceRange? {
    if (at == null || way.startsWith(ENTRY_WAY)) return body.range
    body.sends.firstOrNull { send -> send.at == at }?.let { send -> return send.call ?: body.range }
    return body.statements.firstOrNull { statement -> at in statement.instructions }?.range ?: body.range
}

/**
 * [siteRange] as the Profile tab writes it, lines and columns counted
 * from 1: `<line>:<column> <selector>` for a send, `line <n>` for another
 * instruction, `entry, line <n>` for an entry; empty where the run does
 * not place it, and a send's selector alone where it places only the
 * body.
 */
fun sitePlace(body: Body, at: Int?, way: String): String {
    val range = siteRange(body, at, way)
    val line = range?.let { placed -> (placed.startLine + 1).toString() }
    if (way.startsWith(ENTRY_WAY)) return line?.let { number -> NewspeakBundle.message("devtool.profile.entry", number) }.orEmpty()
    val send = at?.let { index -> body.sends.firstOrNull { candidate -> candidate.at == index } }
    if (send != null) {
        val call = send.call ?: return send.name.orEmpty()
        return listOfNotNull("${call.startLine + 1}:${call.startColumn + 1}", send.name).joinToString(" ")
    }
    return line?.let { number -> NewspeakBundle.message("devtool.profile.line", number) }.orEmpty()
}
