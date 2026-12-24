<?php

namespace Tbtop\Admin\Http;

use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Str;
use Symfony\Component\HttpKernel\Exception\NotFoundHttpException;
use Tbtop\Admin\Dsl\FormBuilder;

/**
 * Serves a modal action's backend data query. The action's query closure runs
 * server-side with the row/selection context and returns arbitrary data the
 * modal body consumes (e.g. a record to prefill a form). Agnostic to "edit".
 */
final class ActionDataController
{
    use AuthorizesPage;

    public function __invoke(Request $request): JsonResponse
    {
        $this->authorizePageGate($request);

        $name = (string) $request->route('tbtopAction');
        $resolved = ResolvedPage::fromRequest($request);
        $action = $resolved->s->reachableAction($name);
        $query = $action?->queryClosure();
        if ($query === null) {
            throw new NotFoundHttpException("Action \"{$name}\" has no data query on this page.");
        }

        $ctx = BulkSelection::ctx($request, $resolved, $name);

        $data = $query($ctx);
        $body = $action->getSpec()['body'] ?? null;
        if ($body instanceof FormBuilder && is_array($data)) {
            // The modal's stored uploads ship with their URLs, as a page form's do.
            $data = $body->applyUploadUrls($data, $this->pageRoute($request), ResolvedPage::routeParams($request));
        }

        return response()->json(['data' => $data]);
    }

    /** The page's route name, which the private-upload view route hangs under. */
    private function pageRoute(Request $request): ?string
    {
        $name = $request->route()?->getName();

        return $name === null ? null : Str::replaceLast('.actionData', '', $name);
    }
}
