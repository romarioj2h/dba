# DBA — MySQL Database Admin

A vibecoded native desktop database admin tool for **MySQL** and **MariaDB**, built with Rust and
[egui](https://github.com/emilk/egui)/eframe. It talks to MySQL servers over TCP using the pure-Rust
`mysql` crate (with optional TLS via rustls).

Only Linux is supported at the moment.

![DBA screenshot](assets/screenshot.png)

## Features

- **Connection management**
  - Add, edit and delete saved MySQL connections.
  - Test a connection (with result shown in the dialog and sidebar).
  - Connections are stored in a JSON config file with user-only permissions (`0600` on Unix).
- **Workspace tabs**
  - Open multiple tables and multiple SQL query editors at the same time.
  - Connecting opens no tabs automatically; pick a table from the left panel or click **+ Query**.
  - The tab strip shows all open tabs with a `×` close button and a **+ Query** button, and
    wraps onto multiple rows when there are more tabs than fit in one line.
  - A tab can also be closed with a **middle mouse click** on it.
  - Re-opening a table activates its existing tab instead of duplicating it.
  - Each table tab keeps its own database/table, pagination, schema, and pending inline edits
    (unsaved edits are marked with `*` in the tab title).
  - Each query tab keeps its own SQL text, results, and error state.
  - Closing the active tab activates a neighboring tab; closing all tabs leaves a placeholder
    where a table or query tab can be opened.
- **Database browsing**
  - List all databases visible to the connected user (`SHOW DATABASES`).
  - Switch the active database from the workspace toolbar.
  - List tables and views in the selected database, with a filter box.
- **Table data**
  - View table rows in a scrollable data grid.
  - Pagination with Previous/Next, configurable page size (10–250 rows), total row count and reload.
  - **Inline row editing** on base tables with a primary key: cells are shown in view mode;
    **double-click a cell** to open its inline editor. Press `Enter` or click elsewhere to leave the
    editor (the change stays pending); `Esc` reverts that cell. Modified cells are highlighted, and
    **Commit Changes** (or `Ctrl+Enter`) saves all edits in a transaction. **Discard** reverts
    unsaved edits. Cells whose values cannot be safely round-tripped (BLOB/binary/bit/generated
    columns) stay read-only.
  - **Add row**: click **+ Add Row** to prepare a new row at the top of the grid, then double-click
    its cells to fill them. Leave a cell untouched to use its default / `AUTO_INCREMENT` value, or
    type a value. Right-click a cell while editing for **Set NULL**, **Set empty string**,
    **Use column default** (new row) and **Revert cell**.
  - Views and tables without a primary key are shown read-only.
- **Schema**
  - List columns with type, nullability, default, key and extra information.
  - Show the `SHOW CREATE TABLE` statement for tables and views.
- **SQL queries**
  - Multi-line SQL editor with `Ctrl+Enter` to run.
  - Autocomplete for table and column names as you type (after a dot, only columns of
    that table are suggested). Use `↑`/`↓` to choose, `Enter` or `Tab` (or click) to accept
    and `Esc` to dismiss.
  - Queries run against the database selected in the toolbar, so unqualified table names
    (e.g. `SELECT * FROM time_zone`) resolve to that database.
  - INSERT/UPDATE/DELETE/DDL statements and multi-statement scripts are supported; the last
    row-producing result set is displayed, and affected row counts are reported.
  - Results are displayed in a grid (capped at 1000 rows), and SQL errors are shown inline.
  - Basic keyword formatting and clear helpers.
- **Appearance**
  - App icon in the window, taskbar (X11) and header (`assets/icon.png`).
  - Dark and light themes, switchable from the **Theme** selector in the top bar and remembered
    across restarts.

## Requirements

- Rust 1.92 or newer.
- Linux with X11 or Wayland (window uses OpenGL via `eframe`/`glow`).
- A reachable MySQL 5.7+/8.x or MariaDB server.

## Build and run

```bash
cargo build --release
./target/release/dba
# or the copy in the project root:
./dba
```

## Usage

1. Click **+ New Connection** in the sidebar.
2. Fill in **Name**, **Host** (default `127.0.0.1`), **Port** (default `3306`), **User**
   (default `root`), **Password**, and an optional default **Database**.
3. Use **Test Connection** to verify the settings, then **Add Connection**.
4. Select the connection in the sidebar and click **Open** (or double-click it).
5. Pick a database in the toolbar and a table in the left panel.
   - **Data** tab: browse rows with pagination.
   - **Schema** tab: inspect columns and the CREATE statement.
   - **Query** tab: write SQL and run it with the button or `Ctrl+Enter`.

Editing or deleting a connection is done from the sidebar buttons; deleting a saved connection
does not affect the server or its databases. Editing the currently open connection reconnects it.

### Configuration location

Saved connections are stored in the platform config directory (via `directories`):

- Linux: `$XDG_CONFIG_HOME/dba/connections.json` (usually `~/.config/dba/connections.json`)
- Theme preference: `$XDG_CONFIG_HOME/dba/settings.json`

Passwords are stored in plain text in that file, readable only by your user (`0600`).

### Desktop icon and launcher (Wayland/KDE/GNOME)

On startup the app automatically installs its Linux desktop integration (matching app id
`dba`), so Wayland/X11 panels and launchers resolve the window icon and can start DBA:

- `~/.local/share/dba/dba.png` — app icon used by the desktop entry
- `~/.local/share/icons/hicolor/256x256/apps/dba.png` — icon theme copy
- `~/.local/share/applications/dba.desktop` — launcher pointing at the running executable

The bundled `assets/dba.desktop` and `assets/icon.png` mirror these files if you prefer to
install them manually (make sure `dba` is on your `PATH`, e.g. copy `./dba` to `~/.local/bin/dba`).

## Keyboard navigation

- `↑` / `↓` and `Home` / `End`: move through the table list while connected, or the
  connections list while disconnected. Moving the table highlight does not load rows.
- Start typing while the table list is active (no field focused): the characters replace the
  filter, filter the table list immediately, and focus the filter box for further typing.
- `Enter` in the table list: open the highlighted table (load its rows and schema).
  Clicking a table with the mouse also opens it immediately.
- `↓` in the table search box: jump into the filtered table list and start highlighting tables
  (subsequent `↑` / `↓` keep moving; `Enter` opens the highlighted table).
- `Enter` in the connections list: open the highlighted connection.
- `←` / `→` in a table tab: switch between its Data and Schema views (unless a text field is
  focused). Use the tab strip to switch between open workspace tabs.
- `Ctrl+Enter` in the Query tab: run the SQL query.
- `Ctrl+Enter` in the Data tab: commit pending row edits / new row.
- In Data tab cell editing (opened by double-click): `Enter` finishes the cell, `Esc` reverts it.

Arrow keys are never hijacked while you are typing in a filter, editor, or dialog field.

## Tests

Unit tests (connection model and value formatting) run without a server:

```bash
cargo test
```

MySQL integration tests are enabled with `DBA_TEST_MYSQL=1` and connection settings from environment
variables. They create and drop temporary `dba_test_*` databases:

```bash
DBA_TEST_MYSQL=1 \
DBA_TEST_MYSQL_HOST=127.0.0.1 \
DBA_TEST_MYSQL_PORT=3306 \
DBA_TEST_MYSQL_USER=root \
DBA_TEST_MYSQL_PASSWORD=secret \
cargo test
```

## Project layout

- `src/main.rs` — eframe entry point and window options.
- `src/app.rs` — application state, connection CRUD, fonts.
- `src/model.rs` — connection/connection-store model and JSON persistence.
- `src/db.rs`, `src/db_value.rs` — MySQL operations and value formatting.
- `src/session.rs` — open-session state: database/tables/columns/pagination.
- `src/query.rs` — query editor state.
- `src/ui/` — sidebar/dialogs, workspace tabs, query tab and result grid widgets.
- Tests live next to the modules (`src/model.rs`, `src/db_tests.rs`, `src/session_tests.rs`).
