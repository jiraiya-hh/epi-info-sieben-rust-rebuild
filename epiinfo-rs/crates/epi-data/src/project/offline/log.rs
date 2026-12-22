pub(super) const SCHEMA: &str = "CREATE TABLE SiebenSendLog (
	GlobalRecordId TEXT PRIMARY KEY, Agreed TEXT, Attempted TEXT, NeedsCheck INTEGER NOT NULL DEFAULT 0)";
