-- Free-form Markdown notes on a task. Not part of the todo.txt line.
ALTER TABLE tasks ADD COLUMN description TEXT NOT NULL DEFAULT '';
