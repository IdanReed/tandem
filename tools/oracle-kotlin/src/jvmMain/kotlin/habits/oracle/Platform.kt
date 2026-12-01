// Harness implementations of upstream platform interfaces.
package habits.oracle

import org.isoron.platform.gui.Image
import org.isoron.platform.io.Database
import org.isoron.platform.io.DatabaseOpener
import org.isoron.platform.io.FileOpener
import org.isoron.platform.io.JavaDatabase
import org.isoron.platform.io.JavaUserFile
import org.isoron.platform.io.ResourceFile
import org.isoron.platform.io.UserFile
import org.isoron.uhabits.core.io.Logger
import org.isoron.uhabits.core.io.Logging
import java.nio.file.Files
import java.nio.file.Paths
import java.nio.file.StandardCopyOption
import java.sql.DriverManager
import java.util.Properties

/**
 * Resources come from the classpath (the build packs uhabits-core/assets/main/migrations
 * into the jar), user files are plain absolute paths. Upstream's JavaFileOpener resolves
 * resources against the working directory and user files under /tmp instead.
 */
object HarnessFileOpener : FileOpener {
    override fun openResourceFile(path: String): ResourceFile = ClasspathResourceFile(path)
    override fun openUserFile(path: String): UserFile = JavaUserFile(Paths.get(path))
}

class ClasspathResourceFile(private val path: String) : ResourceFile {
    private fun stream() = javaClass.classLoader.getResourceAsStream(path)
        ?: throw IllegalStateException("resource not found: $path")

    override suspend fun exists(): Boolean = javaClass.classLoader.getResource(path) != null

    override suspend fun lines(): List<String> = stream().use { it.reader(Charsets.UTF_8).readLines() }

    override suspend fun copyTo(dest: UserFile) {
        val target = (dest as JavaUserFile).path
        target.parent?.let { Files.createDirectories(it) }
        stream().use { Files.copy(it, target, StandardCopyOption.REPLACE_EXISTING) }
    }

    override suspend fun toImage(): Image = throw UnsupportedOperationException("images are not needed by the oracle")
}

/**
 * Upstream's JavaDatabaseOpener with durability off. Every SQLiteEntryList.add is
 * its own autocommit transaction; with fsync each, one 1000-entry import took
 * minutes. Only durability changes: the statements and the stored rows are
 * exactly upstream's.
 */
object HarnessDatabaseOpener : DatabaseOpener {
    override fun open(path: String): Database {
        val props = Properties()
        props.setProperty("synchronous", "OFF")
        props.setProperty("journal_mode", "MEMORY")
        return JavaDatabase(DriverManager.getConnection("jdbc:sqlite:$path", props))
    }
}

/** Upstream's StandardLogging prints to stdout, which carries the JSON responses. */
object StderrLogging : Logging {
    override fun getLogger(name: String): Logger = object : Logger {
        override fun info(msg: String) = System.err.println("[$name] $msg")
        override fun debug(msg: String) = System.err.println("[$name] $msg")
        override fun error(msg: String) = System.err.println("[$name] $msg")
        override fun error(exception: Exception) = exception.printStackTrace(System.err)
    }
}
