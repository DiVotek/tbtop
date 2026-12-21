import { type Kysely, sql } from "kysely";
import type { FolderRow, MediaListQuery, MediaStore, MediaValues } from "../server/media/store";
import { MEDIA_LINK_DISK } from "../server/media/store";
import { decode, encode, folder, like, now } from "./kyselyMediaRows";

type Row = Record<string, unknown>;
type Db = Kysely<Record<string, Row>>;

export interface KyselyMediaOptions {
	table?: string;
	foldersTable?: string;
}

/**
 * The media library's store on Laravel's tbtop_media and tbtop_media_folders
 * tables (createMediaTables() makes them), so a Bun admin and a Laravel app
 * can share one database.
 */
export function kyselyMedia<DB>(db: Kysely<DB>, options: KyselyMediaOptions = {}): MediaStore {
	return new KyselyMediaStore(db as unknown as Db, options);
}

class KyselyMediaStore implements MediaStore {
	private readonly table: string;
	private readonly folders_: string;

	constructor(
		private readonly db: Db,
		options: KyselyMediaOptions,
	) {
		this.table = options.table ?? "tbtop_media";
		this.folders_ = options.foldersTable ?? "tbtop_media_folders";
	}

	async list(q: MediaListQuery) {
		let base = this.db.selectFrom(this.table);
		base =
			q.folderId === null
				? base.where("folder_id", "is", null)
				: base.where("folder_id", "=", q.folderId);
		if (q.search !== "") {
			base = base.where(sql<boolean>`lower(name) like ${like(q.search)} escape '!'`);
		}
		const count = await base
			.select((eb) => eb.fn.countAll<number>().as("count"))
			.executeTakeFirst();
		const rows = await base
			.selectAll()
			.orderBy(q.sort, q.dir)
			.orderBy("id", q.dir)
			.limit(q.limit)
			.offset(q.offset)
			.execute();
		return { rows: rows.map(decode), total: Number(count?.count ?? 0) };
	}

	async find(id: number) {
		const row = await this.db
			.selectFrom(this.table)
			.selectAll()
			.where("id", "=", id)
			.executeTakeFirst();
		return row === undefined ? null : decode(row);
	}

	async insert(values: MediaValues) {
		const stamp = now();
		const id = await this.insertId(this.table, {
			...encode(values),
			created_at: stamp,
			updated_at: stamp,
		});
		const row = await this.find(id);
		if (row === null) {
			throw new Error("kyselyMedia: the new media row is gone.");
		}
		return row;
	}

	async update(id: number, values: Partial<MediaValues>) {
		await this.db
			.updateTable(this.table)
			.set({ ...encode(values), updated_at: now() })
			.where("id", "=", id)
			.execute();
		return this.find(id);
	}

	async delete(id: number) {
		await this.db.deleteFrom(this.table).where("id", "=", id).execute();
	}

	async rasterAfter(after: number, limit: number) {
		const rows = await this.db
			.selectFrom(this.table)
			.selectAll()
			.where("mime", "like", "image/%")
			.where("mime", "!=", "image/svg+xml")
			.where("disk", "!=", MEDIA_LINK_DISK)
			.where("id", ">", after)
			.orderBy("id")
			.limit(limit)
			.execute();
		return rows.map(decode);
	}

	async folders(parentId?: number | null) {
		let q = this.db.selectFrom(this.folders_).select(["id", "name", "parent_id"]);
		if (parentId !== undefined) {
			q =
				parentId === null
					? q.where("parent_id", "is", null)
					: q.where("parent_id", "=", parentId);
		}
		return (await q.orderBy("name").orderBy("id").execute()).map(folder);
	}

	async findFolder(id: number) {
		const row = await this.db
			.selectFrom(this.folders_)
			.select(["id", "name", "parent_id"])
			.where("id", "=", id)
			.executeTakeFirst();
		return row === undefined ? null : folder(row);
	}

	async insertFolder(values: Omit<FolderRow, "id">) {
		const stamp = now();
		const row = {
			name: values.name,
			parent_id: values.parentId,
			created_at: stamp,
			updated_at: stamp,
		};
		return { id: await this.insertId(this.folders_, row), ...values };
	}

	async updateFolder(id: number, values: Partial<Omit<FolderRow, "id">>) {
		const set: Row = { updated_at: now() };
		if (values.name !== undefined) {
			set.name = values.name;
		}
		if (values.parentId !== undefined) {
			set.parent_id = values.parentId;
		}
		await this.db.updateTable(this.folders_).set(set).where("id", "=", id).execute();
		return this.findFolder(id);
	}

	/** The emptiness check and the delete share a transaction, so nothing lands in the folder between them. */
	async deleteFolder(id: number) {
		return this.db.transaction().execute(async (trx) => {
			const found = await trx
				.selectFrom(this.folders_)
				.select("id")
				.where("id", "=", id)
				.executeTakeFirst();
			if (found === undefined) {
				return "missing" as const;
			}
			const file = await trx
				.selectFrom(this.table)
				.select("id")
				.where("folder_id", "=", id)
				.executeTakeFirst();
			const child = await trx
				.selectFrom(this.folders_)
				.select("id")
				.where("parent_id", "=", id)
				.executeTakeFirst();
			if (file !== undefined || child !== undefined) {
				return "not_empty" as const;
			}
			await trx.deleteFrom(this.folders_).where("id", "=", id).execute();
			return "deleted" as const;
		});
	}

	/** RETURNING where the dialect has it (Postgres, SQLite), the driver's insert id elsewhere (MySQL). */
	private async insertId(table: string, values: Row): Promise<number> {
		const insert = this.db.insertInto(table).values(values);
		if (this.db.getExecutor().adapter.supportsReturning) {
			const row = await insert.returning("id").executeTakeFirstOrThrow();
			return Number(row.id);
		}
		const result = await insert.executeTakeFirstOrThrow();
		return Number(result.insertId);
	}
}
