import type { AuthUserRow, AuthUserStore, UpdateGuard } from "./config";

/** Whether `row` still holds what the guard says (null and undefined alike). */
export function guardHolds(row: AuthUserRow, when: UpdateGuard | undefined): boolean {
	if (when === undefined) {
		return true;
	}
	const value = row[when.column] ?? null;
	if (when.below !== undefined) {
		return value === null || Number(value) < when.below;
	}
	return value === (when.equals ?? null);
}

/** An in-process users table, for tests, demos and prototypes. Emails match case-insensitively. */
export function memoryUsers<U extends AuthUserRow>(
	rows: U[] = [],
): AuthUserStore<U> & { rows: U[] } {
	const byId = (id: U["id"]) => rows.find((row) => String(row.id) === String(id)) ?? null;
	return {
		rows,
		find: (id) => (byId(id) === null ? null : { ...(byId(id) as U) }),
		findByEmail(email) {
			const row = rows.find(
				(candidate) => candidate.email.toLowerCase() === email.toLowerCase(),
			);
			return row === undefined ? null : { ...row };
		},
		update(id, patch, when) {
			const row = byId(id);
			if (row === null || !guardHolds(row, when)) {
				return false;
			}
			Object.assign(row, patch);
			return true;
		},
	};
}
