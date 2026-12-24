<?php

namespace Tbtop\Admin\Http;

use Illuminate\Http\Request;
use Inertia\Inertia;
use Inertia\Response;
use Tbtop\Admin\Navigation\BreadcrumbsBuilder;
use Tbtop\Admin\Panels\CurrentPanel;
use Tbtop\Admin\Uploads\UploadFieldUrl;

final class PageController
{
    use AuthorizesPage;

    public function show(Request $request, CurrentPanel $panel): Response
    {
        $this->authorizePageGate($request);

        $resolved = ResolvedPage::fromRequest($request);
        $data = self::formData($resolved, $request);

        $layout = $resolved->page->layout();
        if (! in_array($layout, ['admin', 'center'], strict: true)) {
            throw new \InvalidArgumentException(
                "Invalid page layout '{$layout}'. Allowed values: 'admin', 'center'."
            );
        }

        $props = [
            'slug' => $resolved->page::slug(),
            'title' => $resolved->page->title(),
            'layout' => $layout,
            'structure' => $resolved->tree,
            'data' => $data,
        ];

        if ($resolved->page->subtitle() !== null) {
            $props['subtitle'] = $resolved->page->subtitle();
        }

        if ($resolved->headerActionSources !== []) {
            $props['headerActions'] = $resolved->headerActionNodes();
        }

        // Lets the rail-sidebar shell find the active nav group on pages the
        // sidebar cannot list (route params) or whose URL sits under no nav item.
        $navGroup = $resolved->page::nav()['group'] ?? null;
        if ($navGroup !== null && $navGroup !== '') {
            $props['navGroup'] = (string) $navGroup;
        }

        if ($panel->breadcrumbs()) {
            $props['breadcrumbs'] = BreadcrumbsBuilder::build($resolved->page, $panel);
        }

        return Inertia::render('admin/page', $props)->rootView($panel->rootView());
    }

    /**
     * Each included form's record, keyed by form name, with upload paths
     * turned into URLs.
     *
     * @return array<string, mixed>
     */
    private static function formData(ResolvedPage $resolved, Request $request): array
    {
        $pageRoute = $request->route()->getName();
        $pageParams = ResolvedPage::routeParams($request);
        $data = [];
        foreach ($resolved->s->collectedForms() as $name => $form) {
            // Forms register at construction, before any when() verdict — an
            // excluded one is still here, and its record would ship to a
            // browser that never receives the form.
            if (! $form->isIncluded()) {
                continue;
            }
            $data[$name] = UploadFieldUrl::applyToRecord($form->recordData(), $form->uploadFields(), $pageRoute, $pageParams);
        }

        return $data;
    }
}
