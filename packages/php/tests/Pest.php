<?php

use Illuminate\Http\UploadedFile;
use Tbtop\Admin\Tests\AuthHttpTestCase;
use Tbtop\Admin\Tests\HttpTestCase;
use Tbtop\Admin\Tests\TestCase;
use Tbtop\Admin\Tests\TwoFactorHttpTestCase;

uses(HttpTestCase::class)->in('PageHttpTest.php', 'TableHttpTest.php', 'UploadHttpTest.php', 'LocaleHttpTest.php', 'TranslatableTableTest.php', 'TableFilterTest.php', 'InFilterTest.php', 'BreadcrumbsHttpTest.php', 'SharedPropsTest.php', 'PanelRootRedirectTest.php', 'FormTabsHttpTest.php', 'FormSubmitAttributesHttpTest.php', 'RequiredIfHttpTest.php', 'RichtextEmbedsHttpTest.php');
uses(TestCase::class)->in('TableSummaryTest.php', 'ChildCollectionTest.php', 'DslSerializationTest.php', 'RuleCollectionTest.php', 'FluentValidationRulesTest.php', 'NavBuilderTest.php', 'ContractTest.php', 'ClientLocaleContractTest.php', 'ChromeTest.php', 'ArchTest.php', 'ExampleTest.php', 'InstallCommandTest.php', 'TranslatableFieldTest.php', 'RichtextFieldTest.php', 'CondTest.php', 'CondFieldBuilderTest.php', 'FieldKindParityTest.php', 'FieldTypedModifiersTest.php', 'FieldRegistryTest.php', 'TableFilterSerializationTest.php', 'DaterangeFieldTest.php', 'LayoutNodeTest.php', 'SelectCreatableTest.php', 'ColumnDslTest.php', 'FormBuilderTest.php', 'BreadcrumbsTest.php', 'MediaSsrfGuardTest.php', 'MediaSvgSanitizerTest.php', 'MediaUploadLimitTest.php', 'ImageEncoderTest.php', 'TableTabsDslTest.php', 'UploadFieldConfigTest.php', 'TranslatableModelProjectionTest.php', 'NotificationBuilderTest.php', 'NotificationProjectionTest.php', 'RelationColumnProjectionTest.php', 'ActionPolishTest.php', 'TableEmbeddedDslTest.php', 'TableToolbarDslTest.php', 'ValidationAttributesTest.php', 'PlaceholderFieldTest.php', 'CrudActionHelpersTest.php', 'SoftDeletesDslTest.php', 'RecordActionDefaultTailTest.php', 'ReplicateRestoreForceDeleteLocaleTest.php', 'RecordDefaultsTest.php', 'ReachableEntityTest.php', 'CondToRequiredRuleTest.php', 'RequiredIfFieldTest.php', 'ApiReferenceTest.php', 'WiringDocsParityTest.php', 'StructureWalkTest.php', 'EnvironmentIndicatorTest.php', 'StaticOptionsRuleTest.php', 'DuplicateNamesTest.php', 'InactiveLocalesTest.php', 'FormActionsTest.php', 'HasCopyableTest.php', 'FormLayoutDslTest.php', 'DslDefaultTextsLocaleTest.php', 'EmptyListValueTest.php');

use Tbtop\Admin\Tests\ColumnProjectionHttpTestCase;
use Tbtop\Admin\Tests\HeaderActionsHttpTestCase;
use Tbtop\Admin\Tests\MediaGateHttpTestCase;
use Tbtop\Admin\Tests\MediaHttpTestCase;
use Tbtop\Admin\Tests\NotificationsHttpTestCase;
use Tbtop\Admin\Tests\PageLayoutHttpTestCase;
use Tbtop\Admin\Tests\PanelsHttpTestCase;
use Tbtop\Admin\Tests\RouteCacheSerializationTestCase;
use Tbtop\Admin\Tests\RunsMigrationsTestCase;
use Tbtop\Admin\Tests\TableTabsHttpTestCase;

uses(ColumnProjectionHttpTestCase::class)->in('ColumnProjectionTest.php', 'ColumnProjectionAllowlistTest.php');
uses(TableTabsHttpTestCase::class)->in('TableTabsHttpTest.php');
uses(MediaHttpTestCase::class)->in('MediaHttpTest.php', 'MediaRegenerateTest.php', 'MediaLinkTest.php', 'MediaCoverAndOrientationTest.php');
uses(MediaGateHttpTestCase::class)->in('MediaGateHttpTest.php');
uses(PageLayoutHttpTestCase::class)->in('PageLayoutTest.php');
uses(RunsMigrationsTestCase::class)->in('PackageMigrationsTest.php');
uses(PanelsHttpTestCase::class)->in('PanelsHttpTest.php', 'PanelErrorHttpTest.php', 'PanelSessionHttpTest.php');
uses(NotificationsHttpTestCase::class)->in('NotificationsHttpTest.php');
uses(AuthHttpTestCase::class)->in('AuthLoginHttpTest.php', 'AuthPasswordResetHttpTest.php', 'AuthProfileHttpTest.php', 'AuthEmailVerificationHttpTest.php');
uses(TwoFactorHttpTestCase::class)->in('AuthTwoFactorHttpTest.php', 'AuthTwoFactorProfileHttpTest.php');
uses(HeaderActionsHttpTestCase::class)->in('HeaderActionsHttpTest.php');
uses(RouteCacheSerializationTestCase::class)->in('RouteCacheSerializationTest.php');

use Opis\JsonSchema\Errors\ErrorFormatter;
use Opis\JsonSchema\Validator;
use Tbtop\Admin\Pages\Page;
use Tbtop\Admin\Panels\CurrentPanel;
use Tbtop\Admin\Panels\PanelConfig;

/**
 * A request-scoped panel for unit tests of builders that read CurrentPanel.
 *
 * @param  list<class-string<Page>>  $pages
 */
function panelWithPages(array $pages): CurrentPanel
{
    return new CurrentPanel((new PanelConfig)->id('admin')->prefix('admin')->pages($pages));
}

/** A request-scoped panel with an optional chrome class override. */
function panelWithChrome(?string $chrome): CurrentPanel
{
    $config = (new PanelConfig)->id('admin')->prefix('admin');
    if ($chrome !== null) {
        $config->chrome($chrome);
    }

    return new CurrentPanel($config);
}

const SCHEMA_PATH = __DIR__.'/../../contracts/structure.schema.json';

/** Assert that serialized data conforms to the wire schema (or a $defs sub-schema via $pointer). */
function validateAgainstSchema(mixed $data, string $pointer = ''): void
{
    $validator = new Validator;
    $schema = json_decode((string) file_get_contents(SCHEMA_PATH));
    $validator->resolver()?->registerRaw($schema);
    $result = $validator->validate($data, $schema->{'$id'}.$pointer);
    $error = $result->error();

    expect($result->isValid())->toBeTrue(
        $error ? json_encode((new ErrorFormatter)->format($error)) : '',
    );
}

/** An indexed-colour (palette) PNG upload — the shape pngquant/TinyPNG produce. */
function palettePng(int $side): UploadedFile
{
    $img = imagecreate($side, $side);
    imagecolorallocate($img, 200, 30, 30);
    ob_start();
    imagepng($img);

    return UploadedFile::fake()->createWithContent("palette-{$side}.png", (string) ob_get_clean());
}
