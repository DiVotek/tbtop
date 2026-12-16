<?php

namespace Tbtop\Admin\Media\Models;

use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Support\Carbon;
use Tbtop\Admin\Uploads\ImageSizes;

/**
 * @property int $id
 * @property int|null $folder_id
 * @property string $name
 * @property string $disk
 * @property string $path
 * @property string $mime
 * @property int $size
 * @property int|null $width
 * @property int|null $height
 * @property array<string, Variant>|null $sizes
 * @property string|null $alt
 * @property string|null $description
 * @property array<int, string>|null $tags
 * @property Carbon|null $created_at
 * @property Carbon|null $updated_at
 *
 * @phpstan-import-type Variant from ImageSizes
 */
class Media extends Model
{
    /**
     * The disk of a row that points at files stored elsewhere (Go admin's
     * LinkMedia): its path and variant paths are absolute URLs, used as they
     * are. The library keeps only the row: no file to delete, regenerate or
     * stream.
     */
    public const LINK_DISK = 'url';

    protected $table = 'tbtop_media';

    protected $guarded = [];

    /** @return array<string, string> */
    protected function casts(): array
    {
        return [
            'size' => 'integer',
            'width' => 'integer',
            'height' => 'integer',
            'sizes' => 'array',
            'tags' => 'array',
        ];
    }

    /** The row points at files stored elsewhere (LINK_DISK). */
    public function isLinked(): bool
    {
        return $this->disk === self::LINK_DISK;
    }

    public function folder(): BelongsTo
    {
        return $this->belongsTo(MediaFolder::class, 'folder_id');
    }
}
