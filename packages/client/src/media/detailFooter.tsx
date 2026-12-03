/**
 * DetailFooter — the media detail dialog's footer.
 *
 * Asking to delete swaps the whole footer for the confirmation: the question
 * on its own line, then Cancel + Delete in ConfirmDialog's order. The dialog's
 * own Cancel/Save step aside meanwhile, so one Cancel is ever on screen and a
 * long translated question wraps inside the dialog instead of spilling out.
 */
import { Trash2Icon } from "lucide-react";
import { type ReactNode, useEffect, useRef } from "react";
import { useTranslation } from "../i18n/i18n";
import { Button } from "../ui/button";

interface DetailFooterProps {
	confirmDelete: boolean;
	busy: boolean;
	onAskDelete: () => void;
	onCancelDelete: () => void;
	onDelete: () => void;
	onClose: () => void;
	onSave: () => void;
}

export function DetailFooter(props: DetailFooterProps): ReactNode {
	// Once the confirmation has shown, a later EditActions mount is a return
	// from it, and focus goes back to the Delete trigger.
	const confirmedRef = useRef(false);
	const returning = confirmedRef.current && !props.confirmDelete;
	confirmedRef.current ||= props.confirmDelete;

	return props.confirmDelete ? (
		<DeleteConfirm {...props} />
	) : (
		<EditActions {...props} focusDelete={returning} />
	);
}

function EditActions({
	busy,
	onAskDelete,
	onClose,
	onSave,
	focusDelete,
}: DetailFooterProps & { focusDelete: boolean }): ReactNode {
	const t = useTranslation();
	const deleteRef = useRef<HTMLButtonElement>(null);

	// Cancelling the confirmation unmounts the focused button; without this,
	// focus would fall to <body>.
	useEffect(() => {
		if (focusDelete) {
			deleteRef.current?.focus();
		}
	}, [focusDelete]);

	return (
		<>
			<Button
				ref={deleteRef}
				type="button"
				variant="ghost"
				size="sm"
				className="text-destructive-text hover:text-destructive-text"
				onClick={onAskDelete}
				disabled={busy}
				data-testid="detail-delete-btn"
			>
				<Trash2Icon className="mr-1.5 h-4 w-4" />
				{t("action.delete")}
			</Button>
			<div className="ml-auto flex gap-2">
				<Button type="button" variant="outline" size="sm" disabled={busy} onClick={onClose}>
					{t("action.cancel")}
				</Button>
				<Button
					type="button"
					size="sm"
					onClick={onSave}
					disabled={busy}
					data-testid="detail-save-btn"
				>
					{t("action.save")}
				</Button>
			</div>
		</>
	);
}

function DeleteConfirm({ busy, onCancelDelete, onDelete }: DetailFooterProps): ReactNode {
	const t = useTranslation();
	const confirmRef = useRef<HTMLButtonElement>(null);

	// Like ConfirmDialog: focus the destructive button so Enter confirms.
	useEffect(() => {
		confirmRef.current?.focus();
	}, []);

	return (
		<div className="flex w-full flex-col gap-3" data-testid="detail-delete-confirm">
			<p role="alert" className="text-sm text-muted-foreground">
				{t("media.detail.delete_confirm")}
			</p>
			<div className="flex justify-end gap-2">
				<Button
					type="button"
					variant="outline"
					size="sm"
					onClick={onCancelDelete}
					disabled={busy}
					data-testid="detail-delete-cancel-btn"
				>
					{t("action.cancel")}
				</Button>
				<Button
					ref={confirmRef}
					type="button"
					variant="destructive"
					size="sm"
					onClick={onDelete}
					disabled={busy}
					data-testid="detail-delete-confirm-btn"
				>
					{t("action.delete")}
				</Button>
			</div>
		</div>
	);
}
