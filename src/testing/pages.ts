// The pages the window loads when they are asked for (`App.tsx`: Settings, "To organize",
// E-readers, Missing books, the home page, the reader and its panels, the dialog of the books chosen), taken in before the tests that draw the whole window.
// Their first reading would otherwise come during a test's wait, which a busy computer makes
// longer than the wait. The window's own loading of them is the same: what it imports later is
// there at once.
import "../components/SettingsPage";
import "../components/SortPage";
import "../components/ReaderPage";
import "../components/MissingPage";
import "../components/HomePage";
import "../components/TextPage";
import "../components/AlsoInText";
import "../components/BookReader";
import "../reader/Contents";
import "../reader/Define";
import "../reader/Display";
import "../reader/NotesOver";
import "../reader/NotesPanel";
import "../components/BookNotes";
import "../reader/Search";
import "../reader/AskVoices";
import "../reader/Aloud";
import "../components/EditDialog";
import "../components/ShortcutsDialog";
import "../components/MyReading";
import "../components/ToReadList";
import "../components/FinishedDays";
import "../components/RatingCard";
import "../reader/Ended";
