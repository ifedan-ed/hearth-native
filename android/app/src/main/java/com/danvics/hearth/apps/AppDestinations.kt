package com.danvics.hearth.apps

import androidx.annotation.DrawableRes
import com.danvics.hearth.R
import com.danvics.hearth.core.AppLink

/** Where an app of the account opens. */
sealed interface AppDestination {
    /** A native area of this app. */
    data object Files : AppDestination

    /**
     * Not native yet: Hearth's web screen at [path] in the app's own frame,
     * opened signed in through a one-time web ticket from the core
     * (links.WebScreen).
     */
    data class Web(val path: String) : AppDestination
}

/**
 * The account's apps mapped to the app's navigation (docs/design.md,
 * "Navigation"): where each opens, its icons, and which of them are main
 * places (the phones' pill and the top of the tablets' sidebar) and which
 * are listed under More.
 */
object AppDestinations {
    /** The web's Dashboard: the native Home takes its place. */
    private const val DASHBOARD = "home"

    /** Apps that are main places when the account has them, in this
     *  order after Home and Files. Phones show the first of them in the
     *  pill (MAIN_ON_PHONES); tablets show all at the top of the sidebar. */
    private val MAIN = listOf("mail", "calendar")

    /** How many of [MAIN] fit the phones' pill beside Home, Files and More. */
    const val MAIN_ON_PHONES = 1

    /** Where [app] opens. */
    fun of(app: AppLink): AppDestination = when (app.id) {
        "files" -> AppDestination.Files
        else -> AppDestination.Web(app.path)
    }

    /** The account's main web places, in [MAIN]'s order. */
    fun main(apps: List<AppLink>): List<AppLink> = MAIN.mapNotNull { id -> apps.firstOrNull { it.id == id } }

    /** The rest, in the account's own order: More's list. [shownMain]
     *  are the main places already in the navigation. */
    fun rest(apps: List<AppLink>, shownMain: List<AppLink>): List<AppLink> =
        apps.filter { it.id != "files" && it.id != DASHBOARD && it !in shownMain }

    /** [app]'s icon (Fluent, design/icons.json). */
    @DrawableRes
    fun icon(app: AppLink): Int = icons[app.id]?.first ?: R.drawable.ic_apps

    /** [app]'s icon while it is open: the filled one. */
    @DrawableRes
    fun iconOn(app: AppLink): Int = icons[app.id]?.second ?: R.drawable.ic_apps_on

    private val icons: Map<String, Pair<Int, Int>> = mapOf(
        "home" to (R.drawable.ic_app_home to R.drawable.ic_app_home_on),
        "mail" to (R.drawable.ic_app_mail to R.drawable.ic_app_mail_on),
        "calendar" to (R.drawable.ic_app_calendar to R.drawable.ic_app_calendar_on),
        "contacts" to (R.drawable.ic_app_contacts to R.drawable.ic_app_contacts_on),
        "tasks" to (R.drawable.ic_app_tasks to R.drawable.ic_app_tasks_on),
        "files" to (R.drawable.ic_app_files to R.drawable.ic_app_files_on),
        "photos" to (R.drawable.ic_app_photos to R.drawable.ic_app_photos_on),
        "notes" to (R.drawable.ic_app_notes to R.drawable.ic_app_notes_on),
        "deck" to (R.drawable.ic_app_deck to R.drawable.ic_app_deck_on),
        "references" to (R.drawable.ic_app_references to R.drawable.ic_app_references_on),
        "appointments" to (R.drawable.ic_app_appointments to R.drawable.ic_app_appointments_on),
        "copilot" to (R.drawable.ic_app_copilot to R.drawable.ic_app_copilot_on),
        "teams" to (R.drawable.ic_app_teams to R.drawable.ic_app_teams_on),
        "spaces" to (R.drawable.ic_app_spaces to R.drawable.ic_app_spaces_on),
        "pdf" to (R.drawable.ic_app_pdf to R.drawable.ic_app_pdf_on),
        "passwords" to (R.drawable.ic_app_passwords to R.drawable.ic_app_passwords_on),
        "talk" to (R.drawable.ic_app_talk to R.drawable.ic_app_talk_on),
        "office" to (R.drawable.ic_app_office to R.drawable.ic_app_office_on),
    )
}
